#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

extern crate alloc;

pub mod bit;
pub mod limbs;
pub mod net;
pub mod ops;
pub mod reference;
pub mod strength;
pub mod vec2;
pub mod vec4;
pub mod width;

pub use bit::Bit;
pub use net::{resolve_net, Charge, NetError, NetKind};
pub use strength::{resolve, Drive, Driver, Resolved, Strength};
pub use vec2::Vec2;
pub use vec4::{ParseError, Vec4};
pub use width::Sign;
