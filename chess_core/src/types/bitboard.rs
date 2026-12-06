use crate::types::square::Square;
use core::fmt;
use serde::{Deserialize, Serialize};
use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, Not, Shl, Shr, Sub};

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Bitboard(pub u64);

impl Bitboard {
    pub const EMPTY: Self = Self(0);
    pub const FULL: Self = Self(!0);

    #[inline(always)]
    pub fn new(board: u64) -> Self {
        Bitboard(board)
    }

    #[inline(always)]
    pub fn rank(rank: u8) -> Self {
        Bitboard(0xFF << ((rank - 1) * 8))
    }

    #[inline(always)]
    pub const fn file(file: u8) -> Self {
        Bitboard(0b1000000010000000100000001000000010000000100000001 << (file - 1))
    }

    #[inline(always)]
    pub fn LIGHT_SQUARES() -> Self {
        Bitboard(0x55AA55AA55AA55AA)
    }

    #[inline(always)]
    pub fn DARK_SQUARES() -> Self {
        Bitboard(0xAA55AA55AA55AA55)
    }

    #[inline(always)]
    pub fn set_bit(&mut self, index: u8) {
        self.0 |= 1 << index;
    }

    #[inline(always)]
    pub fn clear_bit(&mut self, index: u8) {
        self.0 &= !(1 << index);
    }

    #[inline(always)]
    pub fn toggle_bit(&mut self, index: u8) {
        self.0 ^= 1 << index;
    }

    #[inline(always)]
    pub fn is_set(&self, index: u8) -> bool {
        (self.0 & (1 << index)) != 0
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }

    #[inline(always)]
    pub fn lsb(self) -> Square {
        Square::new(self.0.trailing_zeros() as u8)
    }

    #[inline(always)]
    pub fn is_edge(&self, index: u8) -> bool {
        index / 8 == 0 || index / 8 == 7 || index % 8 == 0 || index % 8 == 7
    }

    #[inline(always)]
    pub fn count_set(&self) -> u32 {
        self.0.count_ones()
    }

    pub fn to_squares(&self) -> Vec<Square> {
        let mut squares = Vec::with_capacity(self.count_set() as usize);
        let mut bits = self.0;

        while bits != 0 {
            let index = bits.trailing_zeros() as u8;
            bits ^= 1 << index;
            squares.push(Square::new(index));
        }
        squares
    }

    #[inline(always)]
    pub fn shift(&self, bits: i8) -> Bitboard {
        if bits > 0 {
            *self << bits
        } else {
            *self >> -bits
        }
    }
}

impl Iterator for Bitboard {
    type Item = Square;

    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        if self.is_empty() {
            None
        } else {
            let lsb = self.lsb();
            self.0 &= self.0 - 1;
            Some(lsb)
        }
    }
}

impl Sub for Bitboard {
    type Output = Bitboard;

    #[inline(always)]
    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0.wrapping_sub(rhs.0))
    }
}

impl std::ops::Mul for Bitboard {
    type Output = Bitboard;

    #[inline(always)]
    fn mul(self, rhs: Bitboard) -> Bitboard {
        Self(self.0.wrapping_mul(rhs.0))
    }
}

impl std::ops::Mul<u64> for Bitboard {
    type Output = Bitboard;

    #[inline(always)]
    fn mul(self, rhs: u64) -> Bitboard {
        Self(self.0.wrapping_mul(rhs))
    }
}

impl BitAnd for Bitboard {
    type Output = Bitboard;

    #[inline(always)]
    fn bitand(self, rhs: Bitboard) -> Bitboard {
        Self(self.0 & rhs.0)
    }
}

impl BitAnd<u64> for Bitboard {
    type Output = Bitboard;

    #[inline(always)]
    fn bitand(self, rhs: u64) -> Bitboard {
        Self(self.0 & rhs)
    }
}

impl BitOr for Bitboard {
    type Output = Bitboard;

    #[inline(always)]
    fn bitor(self, rhs: Bitboard) -> Bitboard {
        Self(self.0 | rhs.0)
    }
}

impl BitOr<u64> for Bitboard {
    type Output = Bitboard;

    #[inline(always)]
    fn bitor(self, rhs: u64) -> Bitboard {
        Self(self.0 | rhs)
    }
}

impl BitXor for Bitboard {
    type Output = Bitboard;

    #[inline(always)]
    fn bitxor(self, rhs: Bitboard) -> Bitboard {
        Self(self.0 ^ rhs.0)
    }
}

impl BitXor<u64> for Bitboard {
    type Output = Bitboard;

    #[inline(always)]
    fn bitxor(self, rhs: u64) -> Bitboard {
        Self(self.0 ^ rhs)
    }
}

impl Not for Bitboard {
    type Output = Bitboard;

    #[inline(always)]
    fn not(self) -> Bitboard {
        Self(!self.0)
    }
}

impl BitOrAssign<u64> for Bitboard {
    #[inline(always)]
    fn bitor_assign(&mut self, rhs: u64) {
        self.0 |= rhs;
    }
}

impl BitAndAssign<u64> for Bitboard {
    #[inline(always)]
    fn bitand_assign(&mut self, rhs: u64) {
        self.0 &= rhs;
    }
}

impl PartialEq<u64> for Bitboard {
    #[inline(always)]
    fn eq(&self, other_u64_value: &u64) -> bool {
        self.0 == *other_u64_value
    }
}

impl Shl<i8> for Bitboard {
    type Output = Self;

    #[inline(always)]
    fn shl(self, rhs: i8) -> Self::Output {
        let Self(lhs) = self;
        Self(lhs << rhs)
    }
}

impl Shr<i8> for Bitboard {
    type Output = Self;

    #[inline(always)]
    fn shr(self, rhs: i8) -> Self::Output {
        let Self(lhs) = self;
        Self(lhs >> rhs)
    }
}

impl fmt::Display for Bitboard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for rank in (0..8).rev() {
            for file in 0..8 {
                let position = rank * 8 + file;
                if self.is_set(position) {
                    write!(f, "X ");
                } else {
                    write!(f, ". ");
                }
            }
        }
        Ok(())
    }
}
