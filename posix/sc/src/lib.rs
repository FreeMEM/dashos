// Copyright 2014 The syscall.rs Project Developers. See the
// COPYRIGHT file at the top-level directory of this distribution.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

//! Raw system calls for Rust.
//!
//! DashOS: las `syscallN` no ejecutan `syscall` ni `svc`: llaman a la capa de Linux de DashOS
//! (`dashos_posix::llamar`), que hace lo que haría Linux con las llamadas y los servicios de DashOS. Los números (`nr`)
//! son los de Linux, sin cambiar.

#![no_std]

pub mod macros;

#[cfg(target_arch = "x86_64")]
#[path = "platform/linux-x86_64/nr.rs"]
pub mod nr;

#[cfg(target_arch = "aarch64")]
#[path = "platform/linux-aarch64/nr.rs"]
pub mod nr;

#[inline(always)]
pub unsafe fn syscall0(n: usize) -> usize {
    dashos_posix::llamar(n, [0; 6])
}

#[inline(always)]
pub unsafe fn syscall1(n: usize, a1: usize) -> usize {
    dashos_posix::llamar(n, [a1, 0, 0, 0, 0, 0])
}

#[inline(always)]
pub unsafe fn syscall2(n: usize, a1: usize, a2: usize) -> usize {
    dashos_posix::llamar(n, [a1, a2, 0, 0, 0, 0])
}

#[inline(always)]
pub unsafe fn syscall3(n: usize, a1: usize, a2: usize, a3: usize) -> usize {
    dashos_posix::llamar(n, [a1, a2, a3, 0, 0, 0])
}

#[inline(always)]
pub unsafe fn syscall4(n: usize, a1: usize, a2: usize, a3: usize, a4: usize) -> usize {
    dashos_posix::llamar(n, [a1, a2, a3, a4, 0, 0])
}

#[inline(always)]
pub unsafe fn syscall5(n: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize) -> usize {
    dashos_posix::llamar(n, [a1, a2, a3, a4, a5, 0])
}

#[inline(always)]
pub unsafe fn syscall6(n: usize, a1: usize, a2: usize, a3: usize, a4: usize, a5: usize, a6: usize) -> usize {
    dashos_posix::llamar(n, [a1, a2, a3, a4, a5, a6])
}
