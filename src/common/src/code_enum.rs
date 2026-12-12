//! Enums of the codes a field of the original holds, the codes it gives no meaning kept.

/// Declares an enum over a field's integer codes, converted from and to them without loss: a
/// code no variant has is `Other`, kept as read, where the original's `switch` falls through
/// or its comparisons all fail. Its default is code 0's, as the original's zeroed memory.
///
/// A field whose every other code is an error is a [`byte_enum`](crate::byte_enum) instead.
#[macro_export]
macro_rules! code_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident: $code:ty {
            $($(#[$variant_meta:meta])* $variant:ident = $value:literal,)+
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        $vis enum $name {
            $($(#[$variant_meta])* $variant,)+
            /// A code of no meaning of its own, as read: never one of the others'.
            Other($code),
        }

        impl From<$code> for $name {
            fn from(code: $code) -> Self {
                match code {
                    $($value => Self::$variant,)+
                    other => Self::Other(other),
                }
            }
        }

        impl From<$name> for $code {
            fn from(value: $name) -> Self {
                match value {
                    $($name::$variant => $value,)+
                    $name::Other(code) => code,
                }
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::from(0)
            }
        }
    };
}

#[cfg(test)]
mod tests {
    code_enum! {
        /// A sample.
        enum Sample: u16 {
            /// Off.
            Off = 0,
            /// None.
            None = 0xFFFF,
        }
    }

    #[test]
    fn every_code_converts_both_ways() {
        assert_eq!(Sample::from(0), Sample::Off);
        assert_eq!(Sample::from(0xFFFF), Sample::None);
        assert_eq!(Sample::from(7), Sample::Other(7));
        for code in [0, 7, 0xFFFF] {
            assert_eq!(u16::from(Sample::from(code)), code);
        }
    }

    #[test]
    fn the_default_is_code_0_s() {
        assert_eq!(Sample::default(), Sample::Off);
    }
}
