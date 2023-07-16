pub trait AsI64 {
    fn to_i64(self) -> i64;
}

impl AsI64 for u64 {
    fn to_i64(self) -> i64 {
        self.try_into().expect("too big to cast to i64")
    }
}

pub trait AsU64 {
    fn to_u64(self) -> u64;
}

impl AsU64 for i64 {
    fn to_u64(self) -> u64 {
        self.try_into().expect("cannot cast negative to u64")
    }
}

pub trait AsI32 {
    fn to_i32(self) -> i32;
}

impl AsI32 for u16 {
    fn to_i32(self) -> i32 {
        self.into()
    }
}

pub trait AsU16 {
    fn to_u16(self) -> u16;
}

impl AsU16 for i32 {
    fn to_u16(self) -> u16 {
        self.try_into().expect("cannot represent as u16")
    }
}
