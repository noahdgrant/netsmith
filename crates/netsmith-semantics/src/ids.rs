//! The ids of the program's tables. Each is an index: [`DefId`] into `Program::defs`,
//! [`MemberId`] into a definition's `members`, and so on.

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u32);

        impl $name {
            pub fn new(index: usize) -> Self {
                Self(index as u32)
            }

            pub fn index(self) -> usize {
                self.0 as usize
            }
        }
    };
}

id!(
    /// A module: an index into `Program::modules`.
    ModuleId
);
id!(
    /// A definition: an index into `Program::defs`.
    DefId
);
id!(
    /// A member of one definition: an index into its `members`.
    MemberId
);
id!(
    /// An enum: an index into `Program::enums`.
    EnumId
);
id!(
    /// A variant of one enum: an index into its `variants`.
    VariantId
);
id!(
    /// A user function: an index into `Program::fns`.
    FnId
);
id!(
    /// A name bound by a `for`, an aggregate or a function's parameter: an index into its
    /// definition's (or function's) `binders`.
    BinderId
);
id!(
    /// A pool of one part's pin table (page 07b): an index into its `pools`.
    PoolId
);
id!(
    /// A type parameter of one definition: an index into its `params`.
    ParamId
);
id!(
    /// A statement `if` or `match` of one definition: an index into its `branches`.
    BranchId
);
