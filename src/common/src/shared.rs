//! A value its clones share until one of them changes it ([`Shared`]): what makes holding a
//! whole state's copy cheap, to put back when a step is refused.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// A `T` a clone shares: read as a `T`, copied the first time it is changed while shared.
///
/// Its equality is the value's (the same shared value equal without a look).
#[derive(Debug, Clone, Default)]
pub struct Shared<T>(Arc<T>);

impl<T> Shared<T> {
    /// `value`, shared with none.
    #[must_use]
    pub fn new(value: T) -> Self {
        Self(Arc::new(value))
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<I, T: FromIterator<I>> FromIterator<I> for Shared<T> {
    fn from_iter<S: IntoIterator<Item = I>>(items: S) -> Self {
        Self::new(items.into_iter().collect())
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        let Self(value) = self;
        value
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        let Self(value) = self;
        Arc::make_mut(value)
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        let (Self(value), Self(other)) = (self, other);
        Arc::ptr_eq(value, other) || value == other
    }
}

impl<T: Eq> Eq for Shared<T> {}

impl<'a, T> IntoIterator for &'a Shared<T>
where
    &'a T: IntoIterator,
{
    type Item = <&'a T as IntoIterator>::Item;
    type IntoIter = <&'a T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        (&**self).into_iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut Shared<T>
where
    &'a mut T: IntoIterator,
{
    type Item = <&'a mut T as IntoIterator>::Item;
    type IntoIter = <&'a mut T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        (&mut **self).into_iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_is_the_same_value_until_one_changes() {
        let mut first = Shared::new(vec![1, 2]);
        let held = first.clone();
        assert!(std::ptr::eq(&*first, &*held), "shared");
        first.push(3);
        assert_eq!((&*first, &*held), (&vec![1, 2, 3], &vec![1, 2]));
        let alone = std::ptr::from_ref(&*first);
        first.push(4);
        assert!(
            std::ptr::eq(alone, &*first),
            "shared with none: changed in place"
        );
    }

    #[test]
    fn equality_is_the_value_s() {
        let first = Shared::new(vec![1, 2]);
        assert_eq!(first, first.clone());
        assert_eq!(first, Shared::from(vec![1, 2]));
        assert_ne!(first, Shared::default());
    }

    #[test]
    fn it_is_walked_as_its_value() {
        let mut numbers: Shared<Vec<i32>> = [1, 2].into_iter().collect();
        for number in &mut numbers {
            *number *= 2;
        }
        assert_eq!((&numbers).into_iter().copied().sum::<i32>(), 6);
    }
}
