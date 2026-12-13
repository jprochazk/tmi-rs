use core::arch::x86_64::{
  __m512i, _mm512_cmpeq_epi8_mask, _mm512_load_si512, _mm512_loadu_si512, _mm512_maskz_loadu_epi8,
  _mm512_movepi8_mask,
};
use std::arch::x86_64::_mm512_movm_epi8;

#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Vector(__m512i);

impl Vector {
  /// Size in bytes.
  pub const SIZE: usize = 64;

  #[inline]
  pub const fn fill(v: u8) -> Self {
    Self(unsafe { core::mem::transmute::<[u8; 64], __m512i>([v; 64]) })
  }

  /// Load 64 bytes from the given slice into a vector.
  ///
  /// `data[offset..].len()` must be greater than 64 bytes.
  #[inline(always)]
  pub fn load_unaligned(data: &[u8], offset: usize) -> Self {
    unsafe {
      debug_assert!(data[offset..].len() >= 64);
      Self(_mm512_loadu_si512(
        data.as_ptr().add(offset) as *const __m512i
      ))
    }
  }

  /// Load 64 bytes from the given slice into a vector.
  ///
  /// `data[offset..].len()` must be greater than 64 bytes.
  /// The data must be 64-byte aligned.
  #[inline(always)]
  pub fn load_aligned(data: &[u8], offset: usize) -> Self {
    unsafe {
      debug_assert!(data[offset..].len() >= 64);
      debug_assert!(data.as_ptr().add(offset).addr().is_multiple_of(64));
      Self(_mm512_load_si512(
        data.as_ptr().add(offset) as *const __m512i
      ))
    }
  }

  /// Load at most 64 bytes from the given slice into a vector
  /// by loading it into an intermediate buffer on the stack.
  #[inline(always)]
  pub fn load_unaligned_remainder(data: &[u8], offset: usize) -> Self {
    let tail = &data[offset..];
    assert!(tail.len() <= Self::SIZE);
    let mask = ((1u128 << tail.len()) - 1) as u64;
    // SAFETY: The mask keeps us from reading past the end of the slice.
    unsafe { Self(_mm512_maskz_loadu_epi8(mask, tail.as_ptr().cast())) }
  }

  #[inline(always)]
  pub fn eq(self, byte: u8) -> Self {
    unsafe {
      Self(_mm512_movm_epi8(_mm512_cmpeq_epi8_mask(
        self.0,
        Self::fill(byte).0,
      )))
    }
  }

  #[inline(always)]
  pub fn movemask(self) -> Mask {
    unsafe { Mask(_mm512_movepi8_mask(self.0)) }
  }
}

#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Mask(u64);

impl Mask {
  #[inline(always)]
  pub fn bits(self) -> u64 {
    self.0
  }

  #[inline(always)]
  pub fn has_match(&self) -> bool {
    self.0 != 0
  }

  #[inline(always)]
  pub fn first_match(&self) -> Match {
    Match(self.0.trailing_zeros() as usize)
  }

  /// Clear all bits up to and including `m`.
  #[inline(always)]
  pub fn clear_to(&mut self, m: Match) {
    self.0 &= !(0xffff_ffff_ffff_ffff >> (63 - m.0));
  }
}

#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Match(usize);

impl Match {
  #[inline(always)]
  pub fn as_index(&self) -> usize {
    self.0
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn load_unaligned_remainder() {
    let data = [1u8; Vector::SIZE + 1];
    for len in 0..=Vector::SIZE {
      let chunk = Vector::load_unaligned_remainder(&data[..1 + len], 1);
      let ones = chunk.eq(1).movemask().0;
      assert_eq!(ones.trailing_ones() as usize, len);
      assert_eq!(
        chunk.eq(0).movemask().0.leading_ones() as usize,
        Vector::SIZE - len
      );
    }
  }
}
