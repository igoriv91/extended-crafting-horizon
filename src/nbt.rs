//! Reading and writing the NBT the mod API hands out.
pub use mod_api::{Compound, Tag};
use mod_api::{Host, ItemStack};

pub fn field<'a>(compound: &'a Compound, key: &str) -> Option<&'a Tag> {
    compound.get(&key.into())
}

pub fn int(compound: &Compound, key: &str) -> i32 {
    int_or(compound, key, 0)
}

pub fn int_or(compound: &Compound, key: &str, fallback: i32) -> i32 {
    match field(compound, key) {
        Some(&Tag::Int(number)) => number,
        Some(&Tag::Short(number)) => number.into(),
        Some(&Tag::Byte(number)) => number.into(),
        Some(&Tag::Long(number)) => number.try_into().unwrap_or(fallback),
        _ => fallback,
    }
}

pub fn set(compound: &mut Compound, key: &str, number: i32) {
    compound.insert(key.into(), Tag::Int(number));
}

pub fn text(value: &str) -> Tag {
    Tag::String(value.into())
}

pub fn list<'a>(compound: &'a Compound, key: &str) -> &'a [Tag] {
    match field(compound, key) {
        Some(Tag::List(entries)) => entries,
        _ => &[],
    }
}

/// A stack as saved; an empty compound for none, because clients merge what they are sent.
pub fn save(host: &dyn Host, stack: Option<&ItemStack>) -> Tag {
    Tag::Compound(
        stack
            .and_then(|stack| stack.to_saved_nbt(host))
            .unwrap_or_default(),
    )
}

pub fn load(host: &dyn Host, tag: Option<&Tag>) -> Option<ItemStack> {
    match tag? {
        Tag::Compound(stack) if !stack.is_empty() => ItemStack::from_saved_nbt(host, stack),
        _ => None,
    }
}

/// The named entries, for a block entity's update tag.
pub fn only(compound: &Compound, keys: &[&str]) -> Compound {
    keys.iter()
        .filter_map(|&key| Some((key.into(), field(compound, key)?.clone())))
        .collect()
}
