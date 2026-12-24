//! Rust mirror of native/pve-bridge-cpp/include/pve_abi.h.

pub const PVE_ABI_VERSION: u32 = 2;

pub type PveObj = usize;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PveStr {
    pub ptr: *const u8,
    pub len: usize,
}

impl PveStr {
    pub fn new(s: &str) -> PveStr {
        PveStr { ptr: s.as_ptr(), len: s.len() }
    }

    /// The text; bytes that are not UTF-8 are replaced.
    ///
    /// # Safety
    /// `ptr` must be null or point at `len` readable bytes.
    pub unsafe fn text(self) -> String {
        if self.ptr.is_null() {
            return String::new();
        }
        String::from_utf8_lossy(std::slice::from_raw_parts(self.ptr, self.len)).into_owned()
    }
}

pub const PVE_NONE: u32 = 0;
pub const PVE_OBJ: u32 = 1;
pub const PVE_BOOL: u32 = 2;
pub const PVE_INT: u32 = 3;
pub const PVE_FLOAT: u32 = 4;
pub const PVE_STR: u32 = 5;
/// Two floats packed in `i`: x in the low half.
pub const PVE_VEC2: u32 = 6;
/// `prop` points at a property whose value is copied, structs included.
pub const PVE_PROP: u32 = 7;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PveProp {
    pub obj: PveObj,
    pub path: PveStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union PveData {
    pub obj: PveObj,
    pub i: i64,
    pub f: f64,
    pub str: PveStr,
    pub prop: *const PveProp,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PveValue {
    pub kind: u32,
    pub pad: u32,
    pub v: PveData,
}

pub const PVE_OK: i32 = 0;
pub const PVE_NO_OBJECT: i32 = 1;
pub const PVE_NO_FUNCTION: i32 = 2;
pub const PVE_ARG_COUNT: i32 = 3;
pub const PVE_ARG_TYPE: i32 = 4;
pub const PVE_RET_TYPE: i32 = 5;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct PveApi {
    pub version: u32,
    pub log: unsafe extern "C" fn(PveStr),
    pub find_object: unsafe extern "C" fn(PveStr) -> PveObj,
    pub call: unsafe extern "C" fn(PveObj, PveStr, *const PveValue, usize, *mut PveValue) -> i32,
    pub watch: unsafe extern "C" fn(PveStr, PveStr) -> u32,
    /// Read a property; `path` may step through structs and objects ("Slot.Padding.Left").
    pub get: unsafe extern "C" fn(PveObj, PveStr, *mut PveValue) -> i32,
    pub set: unsafe extern "C" fn(PveObj, PveStr, *const PveValue) -> i32,
    pub name: unsafe extern "C" fn(PveObj, *mut PveValue) -> i32,
    /// A weak handle, 0 = none.
    pub keep: unsafe extern "C" fn(PveObj) -> u64,
    /// 0 once the object died.
    pub resolve: unsafe extern "C" fn(u64) -> PveObj,
}
