use crate::common::Span;

#[derive(Debug, Clone, Copy)]
pub(super) struct RawPrefix {
  nick: Option<Span>,
  user: Option<Span>,
  host: Span,
}

impl RawPrefix {
  pub(super) fn get<'src>(&self, src: &'src str) -> Prefix<'src> {
    Prefix {
      nick: self.nick.map(|span| &src[span]),
      user: self.user.map(|span| &src[span]),
      host: &src[self.host],
    }
  }
}

// TODO: have prefix only be two variants: `User` and `Host`
/// A message prefix.
///
/// ```text,ignore
/// :nick!user@host
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prefix<'src> {
  /// The `nick` part of the prefix.
  pub nick: Option<&'src str>,
  /// The `user` part of the prefix.
  pub user: Option<&'src str>,
  /// The `host` part of the prefix.
  pub host: &'src str,
}

impl<'src> std::fmt::Display for Prefix<'src> {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match (self.nick, self.user, self.host) {
      (Some(nick), Some(user), host) => write!(f, "{nick}!{user}@{host}"),
      (Some(nick), None, host) => write!(f, "{nick}@{host}"),
      (None, None, host) => write!(f, "{host}"),
      _ => Ok(()),
    }
  }
}

/// `:nick!user@host <rest>`
#[inline(always)]
pub(super) fn parse(src: &str, pos: &mut usize) -> Option<RawPrefix> {
  if !src[*pos..].starts_with(':') {
    return None;
  }

  // :host <rest>
  // :nick@host <rest>
  // :nick!user@host <rest>
  let bytes = src.as_bytes();

  let start = *pos + 1;
  #[cfg(all(
    feature = "simd",
    target_arch = "x86_64",
    target_feature = "avx512f",
    target_feature = "avx512bw"
  ))]
  {
    use super::wide::Vector;

    let chunk = if bytes.len() - start >= Vector::SIZE {
      Vector::load_unaligned(bytes, start)
    } else {
      Vector::load_unaligned_remainder(bytes, start)
    };
    let spaces = chunk.eq(b' ').movemask();
    if spaces.has_match() {
      let len = spaces.first_match().as_index();
      let mask = (1u64 << len) - 1;
      let bangs = chunk.eq(b'!').movemask().bits() & mask;
      let ats = chunk.eq(b'@').movemask().bits() & mask;
      let end = start + len;

      if bangs.is_power_of_two() && ats.is_power_of_two() && bangs < ats {
        let bang = start + bangs.trailing_zeros() as usize;
        let at = start + ats.trailing_zeros() as usize;
        *pos = end + 1;
        return Some(RawPrefix {
          nick: Some(Span::from(start..bang)),
          user: Some(Span::from(bang + 1..at)),
          host: Span::from(at + 1..end),
        });
      }

      if bangs | ats == 0 {
        *pos = end + 1;
        return Some(RawPrefix {
          nick: None,
          user: None,
          host: Span::from(start..end),
        });
      }
    }
  }

  let mut host_start = start;
  let mut nick = None;
  let mut nick_end = None;
  let mut user = None;
  for i in start..bytes.len() {
    match unsafe { *bytes.get_unchecked(i) } {
      b' ' => {
        let host = Span::from(host_start..i);
        *pos = i + 1;
        return Some(RawPrefix { nick, user, host });
      }
      b'@' => {
        host_start = i + 1;
        if let Some(nick_end) = nick_end {
          user = Some(Span::from(nick_end + 1..i));
        } else {
          nick = Some(Span::from(start..i));
        }
      }
      b'!' => {
        nick = Some(Span::from(start..i));
        nick_end = Some(i);
      }
      _ => {}
    }
  }

  None
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn prefix_boundaries() {
    for len in [1, 58, 59, 60, 61, 128] {
      let host = "h".repeat(len);
      let src = format!(":n!u@{host} PRIVMSG #room :hi! @user");
      let mut pos = 0;
      let prefix = parse(&src, &mut pos).unwrap().get(&src);
      assert_eq!(prefix.nick, Some("n"));
      assert_eq!(prefix.user, Some("u"));
      assert_eq!(prefix.host, host);
      assert_eq!(&src[pos..], "PRIVMSG #room :hi! @user");
    }
  }

  #[test]
  fn prefix_forms() {
    for (src, nick, user, host) in [
      (":host CMD :!@", None, None, "host"),
      (":n@host CMD :!@", Some("n"), None, "host"),
      (":n!u@a@host CMD :!@", Some("n"), Some("u@a"), "host"),
    ] {
      let mut pos = 0;
      let prefix = parse(src, &mut pos).unwrap().get(src);
      assert_eq!(prefix, Prefix { nick, user, host });
      assert_eq!(&src[pos..], "CMD :!@");
    }
  }
}
