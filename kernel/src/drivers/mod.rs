//! Drivers that live inside the kernel (only what is needed to boot and debug).
//! Everything else becomes a module later (see docs/ARCHITECTURE.md).

pub mod ahci;
pub mod e1000;
pub mod gpu;
pub mod gpu_i6;
pub mod gpu_i7;
pub mod gpu_rec; // P6-74 (C-103): `gpu recupereaza`
pub mod gpu_i8;
pub mod gpu_golden;
pub mod gpu_card; // P6-583 (C-206 p. 5): the bridge's `placa`, from memory only
pub mod gpu_i10;
pub mod gpu_i11;
pub mod gpu_i14;
pub mod pasi513_serii;
pub mod gpu_tur;
pub mod hda; // P6-TUF-24: sound (Intel HD Audio)
pub mod keyboard;
pub mod mouse;
pub mod nic;
pub mod nvme;
pub mod rtc;
pub mod rtl8168;
pub mod serial;
pub mod usb;
pub mod wifi; // P6-88 (C-118 W0): `wifi identifica`, read only
