//! Provider-neutral type descriptor.  `native` keeps the provider's own
//! spelling so values with identical representations under different
//! providers are never assumed equivalent.

/// Logical category, coarse enough for grid styling and presentation
/// choices; `DataType::native` carries the precision the category drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeCategory {
    Boolean,
    Integer,
    Float,
    Decimal,
    Text,
    Binary,
    Date,
    Time,
    /// Date-and-time of either flavor; nullability and `native` tell the
    /// rest of the story.
    Timestamp,
    Json,
    Uuid,
    Array,
    Struct,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructField {
    pub name: String,
    pub data_type: DataType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataType {
    pub category: TypeCategory,
    /// The provider's own spelling: "int8", "numeric(10,2)", "ObjectId".
    pub native: String,
    pub nullable: bool,
    pub precision: Option<u32>,
    pub scale: Option<u32>,
    /// Element type for arrays.
    pub element: Option<Box<DataType>>,
    /// Field types for structs (nested documents).
    pub fields: Option<Vec<StructField>>,
}

impl DataType {
    /// Nullable by default; most catalog columns are, and drivers flip it
    /// off explicitly where the provider says otherwise.
    pub fn new(category: TypeCategory, native: impl Into<String>) -> Self {
        DataType {
            category,
            native: native.into(),
            nullable: true,
            precision: None,
            scale: None,
            element: None,
            fields: None,
        }
    }

    pub fn nullable(mut self, nullable: bool) -> Self {
        self.nullable = nullable;
        self
    }

    pub fn not_null(self) -> Self {
        self.nullable(false)
    }

    pub fn with_precision(mut self, precision: u32, scale: Option<u32>) -> Self {
        self.precision = Some(precision);
        self.scale = scale;
        self
    }

    pub fn array_of(mut self, element: DataType) -> Self {
        self.element = Some(Box::new(element));
        self
    }

    pub fn struct_of(mut self, fields: Vec<StructField>) -> Self {
        self.fields = Some(fields);
        self
    }
}
