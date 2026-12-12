//! Typed fields in a byte image: a record kept as upstream's build lays it out in memory, its
//! fields read and written at their offsets.

/// A value an image holds: its bytes, little-endian as upstream's build lays them out.
pub trait Field: Sized {
    /// Its bytes.
    const LEN: usize;
    /// The value `bytes` hold.
    fn decode(bytes: &[u8]) -> Self;
    /// `self` into `bytes`.
    fn encode(self, bytes: &mut [u8]);
}

/// Implements [`Field`] for an integer, little-endian.
macro_rules! integer_field {
    ($($ty:ty),+) => {
        $(impl Field for $ty {
            const LEN: usize = std::mem::size_of::<$ty>();

            fn decode(bytes: &[u8]) -> Self {
                Self::from_le_bytes(bytes.try_into().expect("a field's bytes"))
            }

            fn encode(self, bytes: &mut [u8]) {
                bytes.copy_from_slice(&self.to_le_bytes());
            }
        })+
    };
}

integer_field!(u8, i8, u16, i16, i32);

/// Implements [`Field`](crate::image::Field) for an enum of codes (a
/// [`code_enum`](crate::code_enum)), as its code's integer.
#[macro_export]
macro_rules! code_field {
    ($name:ty: $code:ty) => {
        impl $crate::image::Field for $name {
            const LEN: usize = <$code as $crate::image::Field>::LEN;

            fn decode(bytes: &[u8]) -> Self {
                <$code as $crate::image::Field>::decode(bytes).into()
            }

            fn encode(self, bytes: &mut [u8]) {
                <$code>::from(self).encode(bytes);
            }
        }
    };
}

impl Field for [u8; 2] {
    const LEN: usize = 2;

    fn decode(bytes: &[u8]) -> Self {
        bytes.try_into().expect("two bytes")
    }

    fn encode(self, bytes: &mut [u8]) {
        bytes.copy_from_slice(&self);
    }
}

/// Generates a getter and a setter for each field at its offset in the image: the type has
/// `get(&self, offset)` and `set(&mut self, offset, value)` of any [`Field`](crate::image::Field).
#[macro_export]
macro_rules! image_fields {
    ($($(#[$doc:meta])* $get:ident, $set:ident: $ty:ty = $offset:expr;)*) => {
        $(
            $(#[$doc])*
            #[allow(unreachable_pub, reason = "the image may be its crate's own")]
            #[must_use]
            pub fn $get(&self) -> $ty {
                self.get($offset)
            }

            $(#[$doc])*
            #[allow(unreachable_pub, reason = "the image may be its crate's own")]
            pub fn $set(&mut self, value: $ty) {
                self.set($offset, value);
            }
        )*
    };
}

/// Generates an indexed getter and setter for each array at its offset: an index past the
/// array's end reaches the bytes after it, as upstream's code does.
#[macro_export]
macro_rules! image_arrays {
    ($($(#[$doc:meta])* $get:ident, $set:ident: $ty:ty = $offset:expr;)*) => {
        $(
            $(#[$doc])*
            ///
            /// # Panics
            ///
            /// When `index` reaches past the image.
            #[allow(unreachable_pub, reason = "the image may be its crate's own")]
            #[must_use]
            pub fn $get(&self, index: usize) -> $ty {
                self.get($offset + index * <$ty as $crate::image::Field>::LEN)
            }

            $(#[$doc])*
            ///
            /// # Panics
            ///
            /// When `index` reaches past the image.
            #[allow(unreachable_pub, reason = "the image may be its crate's own")]
            pub fn $set(&mut self, index: usize, value: $ty) {
                self.set($offset + index * <$ty as $crate::image::Field>::LEN, value);
            }
        )*
    };
}

#[cfg(test)]
#[expect(clippy::indexing_slicing, reason = "the test's own image")]
mod tests {
    use super::*;

    /// An image of 8 bytes.
    #[derive(Default)]
    struct Image([u8; 8]);

    impl Image {
        fn get<T: Field>(&self, offset: usize) -> T {
            T::decode(&self.0[offset..offset + T::LEN])
        }

        fn set<T: Field>(&mut self, offset: usize, value: T) {
            value.encode(&mut self.0[offset..offset + T::LEN]);
        }

        image_fields! {
            /// A word.
            word, set_word: u16 = 0;
            /// Two bytes.
            pair, set_pair: [u8; 2] = 2;
        }

        image_arrays! {
            /// Words.
            words, set_words: i16 = 4;
        }
    }

    #[test]
    fn a_field_is_its_bytes_little_endian_at_its_offset() {
        let mut image = Image::default();
        image.set_word(0x0102);
        image.set_pair([8, 9]);
        image.set_words(1, -2);
        assert_eq!(image.0, [2, 1, 8, 9, 0, 0, 0xFE, 0xFF]);
        assert_eq!((image.word(), image.pair()), (0x0102, [8, 9]));
        assert_eq!((image.words(0), image.words(1)), (0, -2));
    }
}
