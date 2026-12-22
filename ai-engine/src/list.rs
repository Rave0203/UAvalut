//! 複製の軽い一覧。
//!
//! NPCの先読みは、1手試すたびに盤面を丸ごと複製する。手札や山札の一覧の多くは、その1手では変わらない。
//! そこで、複製した盤面どうしで同じ一覧を共有し、書き換えるときに初めて写しを作る。
//! 空の一覧は「何もない」という印だけを持つ。使い方は `Vec` と同じ。

use std::fmt;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

pub struct List<T>(Option<Arc<Vec<T>>>);

impl<T> List<T> {
    pub const fn new() -> Self {
        List(None)
    }

    /// 空にする。共有している一覧を写さずに手放す。
    pub fn clear(&mut self) {
        self.0 = None;
    }
}

impl<T: Clone> List<T> {
    /// 中身を `Vec` にして返す。
    pub fn into_vec(self) -> Vec<T> {
        self.0.map_or_else(Vec::new, Arc::unwrap_or_clone)
    }
}

impl<T> Clone for List<T> {
    fn clone(&self) -> Self {
        List(self.0.clone())
    }
}

impl<T> Default for List<T> {
    fn default() -> Self {
        List(None)
    }
}

impl<T: fmt::Debug + 'static> fmt::Debug for List<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}

impl<T: PartialEq + 'static> PartialEq for List<T> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl<T: 'static> Deref for List<T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Vec<T> {
        match &self.0 {
            Some(v) => v,
            None => const { &Vec::new() },
        }
    }
}

impl<T: Clone + 'static> DerefMut for List<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        Arc::make_mut(self.0.get_or_insert_with(Default::default))
    }
}

impl<T> From<Vec<T>> for List<T> {
    fn from(v: Vec<T>) -> Self {
        List(if v.is_empty() { None } else { Some(Arc::new(v)) })
    }
}

impl<T> FromIterator<T> for List<T> {
    fn from_iter<I: IntoIterator<Item = T>>(it: I) -> Self {
        Vec::from_iter(it).into()
    }
}

impl<T: Clone> IntoIterator for List<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}

impl<'a, T: 'static> IntoIterator for &'a List<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_to_a_copy_leaves_the_original_alone() {
        let a: List<u16> = vec![1, 2].into();
        let mut b = a.clone();
        b.push(3);
        assert_eq!((a.as_slice(), b.as_slice()), (&[1, 2][..], &[1, 2, 3][..]));
        b.clear();
        assert!(b.is_empty() && a.len() == 2);
        b.push(4);
        assert_eq!(b.into_vec(), vec![4]);
    }
}
