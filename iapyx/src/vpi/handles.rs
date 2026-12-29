//! The opaque handles a VPI client holds: design objects, iterators and
//! callbacks.
//!
//! A [`Token`] is what stands behind a `vpiHandle`. A table resolves it only
//! as the kind it was issued as, and a token whose entry is gone stays gone:
//! the storage is reused under a new generation, so an old token never names
//! a later entry. The rules are in `docs/vpi.md`, under "Handles and
//! callbacks".

use std::collections::HashMap;
use std::iter::Peekable;

use super::{Handle, Items};

const INDEX_BITS: u32 = 32;
const GENERATION_BITS: u32 = 30;
const LAST_GENERATION: u32 = (1 << GENERATION_BITS) - 1;

/// An opaque handle. Its bits are never zero, so zero can stand for NULL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Token(u64);

impl Token {
    fn new(kind: Kind, generation: u32, index: u32) -> Self {
        let kind = kind as u64;
        Token(
            kind << (INDEX_BITS + GENERATION_BITS)
                | u64::from(generation) << INDEX_BITS
                | u64::from(index),
        )
    }

    /// The bits a client may keep.
    pub fn to_bits(self) -> u64 {
        self.0
    }

    /// The token of bits a client gave back. Any value is safe: a table
    /// answers [`HandleError::Unknown`] to bits it did not issue.
    pub fn from_bits(bits: u64) -> Self {
        Token(bits)
    }

    /// The kind the token was issued as.
    pub fn kind(self) -> Option<Kind> {
        match self.0 >> (INDEX_BITS + GENERATION_BITS) {
            1 => Some(Kind::Object),
            2 => Some(Kind::Iterator),
            3 => Some(Kind::Callback),
            _ => None,
        }
    }

    fn index(self) -> usize {
        self.0 as u32 as usize
    }

    fn generation(self) -> u32 {
        (self.0 >> INDEX_BITS) as u32 & LAST_GENERATION
    }
}

/// What a handle stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Object = 1,
    Iterator = 2,
    Callback = 3,
}

/// Why a handle does not resolve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleError {
    /// The table never issued these bits.
    Unknown,
    /// The handle is of another kind than the one asked for.
    WrongKind(Kind),
    /// The entry of the handle has been freed.
    Freed,
}

/// Entries that are freed and whose storage is reused.
#[derive(Debug)]
struct Slots<T> {
    slots: Vec<(u32, Option<T>)>,
    free: Vec<u32>,
}

impl<T> Slots<T> {
    fn new() -> Self {
        Slots {
            slots: Vec::new(),
            free: Vec::new(),
        }
    }

    fn insert(&mut self, kind: Kind, value: T) -> Token {
        let index = self.free.pop().unwrap_or_else(|| {
            let index = u32::try_from(self.slots.len()).expect("fewer than 2^32 live handles");
            self.slots.push((0, None));
            index
        });
        let slot = &mut self.slots[index as usize];
        slot.1 = Some(value);
        Token::new(kind, slot.0, index)
    }

    /// The slot of a token of this kind whose entry is still there.
    fn check(&self, kind: Kind, token: Token) -> Result<usize, HandleError> {
        expect_kind(kind, token)?;
        let (generation, value) = self.slots.get(token.index()).ok_or(HandleError::Unknown)?;
        if token.generation() == *generation && value.is_some() {
            Ok(token.index())
        } else if token.generation() < *generation
            || (*generation == LAST_GENERATION && value.is_none())
        {
            Err(HandleError::Freed)
        } else {
            Err(HandleError::Unknown)
        }
    }

    fn get(&self, kind: Kind, token: Token) -> Result<&T, HandleError> {
        let index = self.check(kind, token)?;
        self.slots[index].1.as_ref().ok_or(HandleError::Freed)
    }

    fn get_mut(&mut self, kind: Kind, token: Token) -> Result<&mut T, HandleError> {
        let index = self.check(kind, token)?;
        self.slots[index].1.as_mut().ok_or(HandleError::Freed)
    }

    fn remove(&mut self, kind: Kind, token: Token) -> Result<T, HandleError> {
        let index = self.check(kind, token)?;
        let slot = &mut self.slots[index];
        let value = slot.1.take().ok_or(HandleError::Freed)?;
        // A slot out of generations is left empty for good.
        if slot.0 < LAST_GENERATION {
            slot.0 += 1;
            self.free.push(index as u32);
        }
        Ok(value)
    }
}

fn expect_kind(kind: Kind, token: Token) -> Result<(), HandleError> {
    match token.kind() {
        Some(found) if found == kind => Ok(()),
        Some(found) => Err(HandleError::WrongKind(found)),
        None => Err(HandleError::Unknown),
    }
}

/// The handles of one simulation. `C` is what a callback handle stands for.
#[derive(Debug)]
pub struct HandleTable<C> {
    /// Object handles are never freed (`docs/vpi.md`, W1).
    objects: Vec<Handle>,
    issued: HashMap<Handle, Token>,
    iterators: Slots<Peekable<Items>>,
    callbacks: Slots<C>,
}

impl<C> Default for HandleTable<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C> HandleTable<C> {
    pub fn new() -> Self {
        HandleTable {
            objects: Vec::new(),
            issued: HashMap::new(),
            iterators: Slots::new(),
            callbacks: Slots::new(),
        }
    }

    /// The handle of a design object: the same one each time it is asked for,
    /// valid as long as the table.
    pub fn object(&mut self, object: Handle) -> Token {
        let objects = &mut self.objects;
        *self.issued.entry(object).or_insert_with(|| {
            let index = u32::try_from(objects.len()).expect("fewer than 2^32 objects");
            objects.push(object);
            Token::new(Kind::Object, 0, index)
        })
    }

    /// The design object of an object handle.
    pub fn resolve(&self, token: Token) -> Result<Handle, HandleError> {
        expect_kind(Kind::Object, token)?;
        match self.objects.get(token.index()) {
            Some(&object) if token.generation() == 0 => Ok(object),
            _ => Err(HandleError::Unknown),
        }
    }

    /// The handle of an iteration, as `vpi_iterate` answers: none when there
    /// is nothing to scan.
    pub fn iterate(&mut self, items: Items) -> Option<Token> {
        let mut items = items.peekable();
        items.peek()?;
        Some(self.iterators.insert(Kind::Iterator, items))
    }

    /// The handle of the next object of an iteration. `None` ends it and
    /// frees the iterator.
    pub fn scan(&mut self, iterator: Token) -> Result<Option<Token>, HandleError> {
        match self.iterators.get_mut(Kind::Iterator, iterator)?.next() {
            Some(object) => Ok(Some(self.object(object))),
            None => {
                self.iterators.remove(Kind::Iterator, iterator).map(drop)?;
                Ok(None)
            }
        }
    }

    /// `vpi_free_object`: frees an iterator that was not exhausted. An object
    /// handle stays valid and freeing it does nothing. A callback is removed
    /// through the registry and not here.
    pub fn free(&mut self, token: Token) -> Result<(), HandleError> {
        if token.kind() == Some(Kind::Object) {
            return self.resolve(token).map(drop);
        }
        self.iterators.remove(Kind::Iterator, token).map(drop)
    }

    pub(super) fn insert_callback(&mut self, callback: C) -> Token {
        self.callbacks.insert(Kind::Callback, callback)
    }

    pub(super) fn callback(&self, token: Token) -> Result<&C, HandleError> {
        self.callbacks.get(Kind::Callback, token)
    }

    pub(super) fn remove_callback(&mut self, token: Token) -> Result<C, HandleError> {
        self.callbacks.remove(Kind::Callback, token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_out_of_generations_is_not_reused() {
        let mut slots = Slots::new();
        let first = slots.insert(Kind::Callback, 1);
        slots.remove(Kind::Callback, first).unwrap();
        slots.slots[0].0 = LAST_GENERATION;
        let last = slots.insert(Kind::Callback, 2);
        assert_eq!(last.index(), 0);
        assert_eq!(slots.remove(Kind::Callback, last), Ok(2));
        assert_eq!(slots.get(Kind::Callback, last), Err(HandleError::Freed));
        assert_eq!(slots.get(Kind::Callback, first), Err(HandleError::Freed));
        assert_eq!(slots.insert(Kind::Callback, 3).index(), 1);
    }
}
