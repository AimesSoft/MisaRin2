use std::collections::HashMap;
use std::ops::Range;

use thiserror::Error;

pub use crate::sections::image_resources_section::image_resource::ImageResource;
use crate::sections::image_resources_section::image_resource::SlicesImageResource;
use crate::sections::PsdCursor;

const EXPECTED_RESOURCE_BLOCK_SIGNATURE: [u8; 4] = [56, 66, 73, 77]; // "8BIM"
const EXPECTED_DESCRIPTOR_VERSION: u32 = 16;
const RESOURCE_GLOBAL_ANGLE: i16 = 1037;
const RESOURCE_ICC_PROFILE: i16 = 1039;
const RESOURCE_GLOBAL_ALTITUDE: i16 = 1049;
const RESOURCE_SLICES_INFO: i16 = 1050;

mod image_resource;

struct ImageResourcesBlock {
    resource_id: i16,
    _name: String,
    data_range: Range<usize>,
}

#[derive(Debug)]
pub struct ImageResourcesSection {
    pub(crate) resources: Vec<ImageResource>,
    pub(crate) icc_profile: Option<Vec<u8>>,
    pub(crate) global_angle: Option<i32>,
    pub(crate) global_altitude: Option<i32>,
}

/// Represents a malformed resource block
#[derive(Debug, PartialEq, Error)]
pub enum ImageResourcesSectionError {
    #[error(
        r#"The first four bytes (indices 0-3) must always equal [56, 66, 73, 77],
         which in string form is '8BIM'."#
    )]
    InvalidSignature {},

    #[error("Invalid resource descriptor: {0}")]
    InvalidResource(ImageResourcesDescriptorError),
}

impl ImageResourcesSection {
    /// Parse the Image Resources section safely without panicking.
    /// Non-essential or unsupported resource blocks (including unsupported slice versions)
    /// are skipped gracefully.
    pub fn from_bytes(bytes: &[u8]) -> Result<ImageResourcesSection, ImageResourcesSectionError> {
        let mut resources = Vec::new();
        let mut icc_profile = None;
        let mut global_angle = None;
        let mut global_altitude = None;
        if bytes.len() < 4 {
            return Ok(ImageResourcesSection {
                resources,
                icc_profile,
                global_angle,
                global_altitude,
            });
        }

        let mut cursor = PsdCursor::new(bytes);
        let length = match cursor.try_read_u32() {
            Ok(v) => v as u64,
            Err(_) => {
                return Ok(ImageResourcesSection {
                    resources,
                    icc_profile,
                    global_angle,
                    global_altitude,
                })
            }
        };

        let section_end = 4u64.saturating_add(length).min(bytes.len() as u64);

        while cursor.position().saturating_add(12) <= section_end {
            let block = match ImageResourcesSection::read_resource_block(&mut cursor, section_end) {
                Ok(Some(b)) => b,
                Ok(None) | Err(_) => break,
            };

            if block.resource_id == RESOURCE_ICC_PROFILE {
                if let Some(icc_bytes) = bytes.get(block.data_range) {
                    if !icc_bytes.is_empty() {
                        icc_profile = Some(icc_bytes.to_vec());
                    }
                }
            } else if block.resource_id == RESOURCE_GLOBAL_ANGLE {
                if let Some(raw) = bytes.get(block.data_range) {
                    if raw.len() >= 4 {
                        global_angle = Some(i32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]));
                    }
                }
            } else if block.resource_id == RESOURCE_GLOBAL_ALTITUDE {
                if let Some(raw) = bytes.get(block.data_range) {
                    if raw.len() >= 4 {
                        global_altitude =
                            Some(i32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]));
                    }
                }
            } else if block.resource_id == RESOURCE_SLICES_INFO {
                if let Some(slice_bytes) = bytes.get(block.data_range) {
                    if let Ok(slices_image_resource) =
                        ImageResourcesSection::read_slice_block(slice_bytes)
                    {
                        resources.push(ImageResource::Slices(slices_image_resource));
                    }
                }
            }
        }

        Ok(ImageResourcesSection {
            resources,
            icc_profile,
            global_angle,
            global_altitude,
        })
    }

    fn read_resource_block(
        cursor: &mut PsdCursor,
        section_end: u64,
    ) -> Result<Option<ImageResourcesBlock>, ImageResourcesSectionError> {
        let signature = match cursor.try_read_4() {
            Ok(s) => s,
            Err(_) => return Ok(None),
        };
        // Accept standard Photoshop / ImageReady / third-party signatures; stop on unknown junk
        let valid_sig = signature == EXPECTED_RESOURCE_BLOCK_SIGNATURE
            || signature == b"MeSa"
            || signature == b"AgHg"
            || signature == b"PHUT"
            || signature == b"DCSR";
        if !valid_sig {
            return Ok(None);
        }

        let resource_id = match cursor.try_read_i16() {
            Ok(id) => id,
            Err(_) => return Ok(None),
        };
        let name = match cursor.try_read_pascal_string() {
            Ok(n) => n,
            Err(_) => return Ok(None),
        };

        if cursor.position().saturating_add(4) > section_end {
            return Ok(None);
        }
        let raw_data_len = match cursor.try_read_u32() {
            Ok(l) => l as u64,
            Err(_) => return Ok(None),
        };
        let pos = cursor.position();
        let data_end = pos.saturating_add(raw_data_len).min(section_end);
        // Resource data is padded to an even number of bytes
        let padded_len = raw_data_len.saturating_add(raw_data_len % 2);
        let next_pos = pos.saturating_add(padded_len).min(section_end);

        if cursor.try_seek(next_pos).is_err() {
            return Ok(None);
        }

        Ok(Some(ImageResourcesBlock {
            resource_id,
            _name: name,
            data_range: Range {
                start: pos as usize,
                end: data_end as usize,
            },
        }))
    }

    fn read_slice_block(
        bytes: &[u8],
    ) -> Result<SlicesImageResource, ImageResourcesDescriptorError> {
        let mut cursor = PsdCursor::new(bytes);

        let version = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        if version == 6 {
            let _top = cursor
                .try_read_i32()
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
            let _left = cursor
                .try_read_i32()
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
            let _bottom = cursor
                .try_read_i32()
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
            let _right = cursor
                .try_read_i32()
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

            let group_of_slices_name = cursor
                .try_read_unicode_string_padding(1)
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

            let number_of_slices = cursor
                .try_read_u32()
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

            let mut descriptors = Vec::new();
            for _ in 0..number_of_slices {
                if let Some(v) = ImageResourcesSection::read_slice_body(&mut cursor)? {
                    descriptors.push(v);
                }
            }

            return Ok(SlicesImageResource {
                name: group_of_slices_name,
                descriptors,
            });
        }
        if version == 7 || version == 8 {
            let descriptor_version = cursor
                .try_read_i32()
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
            if descriptor_version != 16 {
                return Err(ImageResourcesDescriptorError::UnsupportedSliceVersion {
                    version: descriptor_version,
                });
            }
            let descriptor = DescriptorStructure::read_descriptor_structure(&mut cursor)?;
            return Ok(SlicesImageResource {
                name: descriptor.name.clone(),
                descriptors: vec![descriptor],
            });
        }
        Err(ImageResourcesDescriptorError::UnsupportedSliceVersion { version })
    }

    fn read_slice_body(
        cursor: &mut PsdCursor,
    ) -> Result<Option<DescriptorStructure>, ImageResourcesDescriptorError> {
        let _slice_id = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let _group_id = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let origin = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

        if origin == 1 {
            let _ = cursor
                .try_read_i32()
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        }

        let _name = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

        let _type = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

        let _top = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let _left = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let _bottom = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let _right = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

        let _url = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let _target = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let _message = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let _alt_tag = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

        let _cell_text_html = cursor
            .try_read_1()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let _cell_text = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

        let _horizontal_alignment = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let _vertical_alignment = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let _argb_color = cursor
            .try_read_i32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

        let pos = cursor.position();
        let descriptor_version = match cursor.try_peek_u32() {
            Ok(v) => v,
            Err(_) => return Ok(None),
        };

        Ok(if descriptor_version == EXPECTED_DESCRIPTOR_VERSION {
            cursor
                .try_read_4()
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

            let descriptor = DescriptorStructure::read_descriptor_structure(cursor)?;
            if descriptor.class_id.as_slice() == [0, 0, 0, 0] {
                let _ = cursor.try_seek(pos);
            }

            Some(descriptor)
        } else {
            None
        })
    }
}

/// Photoshop Descriptor structure
#[derive(Debug)]
pub struct DescriptorStructure {
    pub name: String,
    pub fields: HashMap<String, DescriptorField>,
    pub class_id: Vec<u8>,
}

/// Photoshop Descriptor field value
#[derive(Debug)]
pub enum DescriptorField {
    /// Descriptor as field
    Descriptor(DescriptorStructure),
    /// A list of special reference fields
    Reference(Vec<DescriptorField>),
    /// Float field with unit
    UnitFloat(UnitFloatStructure),
    /// Double-precision floating-point number
    Double(f64),
    /// Class structure
    Class(ClassStructure),
    /// Text
    String(String),
    /// Enumerated reference
    EnumeratedReference(EnumeratedReference),
    /// Offset
    Offset(OffsetStructure),
    /// Boolean value
    Boolean(bool),
    /// Alias
    Alias(AliasStructure),
    /// A list of fields
    List(Vec<DescriptorField>),
    /// 64bit integer number
    LargeInteger(i64),
    /// 32bit integer number
    Integer(i32),
    /// Enumerated descriptor
    EnumeratedDescriptor(EnumeratedDescriptor),
    /// Raw bytes data
    RawData(Vec<u8>),
    /// Property reference field
    Property(PropertyStructure),
    /// Identifier reference field
    Identifier(i32),
    /// Index reference field
    Index(i32),
    /// Name reference field
    Name(NameStructure),
}

#[derive(Debug)]
pub struct PropertyStructure {
    pub name: String,
    pub class_id: Vec<u8>,
    pub key_id: Vec<u8>,
}

/// Float value paired with a Photoshop unit.
#[derive(Debug)]
pub enum UnitFloatStructure {
    /// Base degrees
    Angle(f64),
    /// Base per inch
    Density(f64),
    /// Base 72ppi
    Distance(f64),
    /// Base coerced / unitless (`#Nne` or unknown unit)
    None(f64),
    /// Unit value (`#Prc`)
    Percent(f64),
    /// Tagged pixel unit value (`#Pxl`)
    Pixels(f64),
    /// Points unit value (`#Pnt`)
    Points(f64),
}

const UNIT_FLOAT_ANGLE: &[u8; 4] = b"#Ang";
const UNIT_FLOAT_DENSITY: &[u8; 4] = b"#Rsl";
const UNIT_FLOAT_DISTANCE: &[u8; 4] = b"#Rlt";
const UNIT_FLOAT_NONE: &[u8; 4] = b"#Nne";
const UNIT_FLOAT_PERCENT: &[u8; 4] = b"#Prc";
const UNIT_FLOAT_PIXELS: &[u8; 4] = b"#Pxl";
const UNIT_FLOAT_POINTS: &[u8; 4] = b"#Pnt";

#[derive(Debug)]
pub struct ClassStructure {
    pub name: String,
    pub class_id: Vec<u8>,
}

#[derive(Debug)]
pub struct EnumeratedReference {
    pub name: String,
    pub class_id: Vec<u8>,
    pub key_id: Vec<u8>,
    pub enum_field: Vec<u8>,
}

#[derive(Debug)]
pub struct OffsetStructure {
    pub name: String,
    pub class_id: Vec<u8>,
    pub offset: u32,
}

#[derive(Debug)]
pub struct AliasStructure {
    pub data: Vec<u8>,
}

#[derive(Debug)]
pub struct EnumeratedDescriptor {
    pub type_field: Vec<u8>,
    pub enum_field: Vec<u8>,
}

#[derive(Debug)]
pub struct NameStructure {
    pub name: String,
    pub class_id: Vec<u8>,
    pub value: String,
}

const OS_TYPE_REFERENCE: &[u8; 4] = b"obj ";
const OS_TYPE_DESCRIPTOR: &[u8; 4] = b"Objc";
const OS_TYPE_LIST: &[u8; 4] = b"VlLs";
const OS_TYPE_DOUBLE: &[u8; 4] = b"doub";
const OS_TYPE_UNIT_FLOAT: &[u8; 4] = b"UntF";
const OS_TYPE_TEXT: &[u8; 4] = b"TEXT";
const OS_TYPE_ENUMERATED: &[u8; 4] = b"enum";
const OS_TYPE_INTEGER: &[u8; 4] = b"long";
const OS_TYPE_LARGE_INTEGER: &[u8; 4] = b"comp";
const OS_TYPE_BOOL: &[u8; 4] = b"bool";
const OS_TYPE_GLOBAL_OBJECT: &[u8; 4] = b"GlbO";
const OS_TYPE_CLASS: &[u8; 4] = b"type";
const OS_TYPE_CLASS2: &[u8; 4] = b"GlbC";
const OS_TYPE_ALIAS: &[u8; 4] = b"alis";
const OS_TYPE_RAW_DATA: &[u8; 4] = b"tdta";

const OS_TYPE_PROPERTY: &[u8; 4] = b"prop";
const OS_TYPE_CLASS3: &[u8; 4] = b"Clss";
const OS_TYPE_ENUMERATED_REFERENCE: &[u8; 4] = b"Enmr";
const OS_TYPE_OFFSET: &[u8; 4] = b"rele";
const OS_TYPE_IDENTIFIER: &[u8; 4] = b"Idnt";
const OS_TYPE_INDEX: &[u8; 4] = b"indx";
const OS_TYPE_NAME: &[u8; 4] = b"name";

const MAX_DESCRIPTOR_DEPTH: usize = 64;

#[derive(Debug, PartialEq, Error)]
pub enum ImageResourcesDescriptorError {
    #[error(r#"Invalid TypeOS field."#)]
    InvalidTypeOS {},
    #[error(r#"Invalid unit name."#)]
    InvalidUnitName {},
    #[error("Unexpected end of descriptor resource data")]
    UnexpectedEof {},
    #[error("Unsupported slices resource format version {version}")]
    UnsupportedSliceVersion { version: i32 },
    #[error("Descriptor nesting exceeded maximum depth ({max_depth})")]
    MaxDepthExceeded { max_depth: usize },
}

impl DescriptorStructure {
    pub(crate) fn read_descriptor_structure(
        cursor: &mut PsdCursor,
    ) -> Result<DescriptorStructure, ImageResourcesDescriptorError> {
        DescriptorStructure::read_descriptor_structure_with_depth(cursor, 0)
    }

    fn read_descriptor_structure_with_depth(
        cursor: &mut PsdCursor,
        depth: usize,
    ) -> Result<DescriptorStructure, ImageResourcesDescriptorError> {
        if depth >= MAX_DESCRIPTOR_DEPTH {
            return Err(ImageResourcesDescriptorError::MaxDepthExceeded {
                max_depth: MAX_DESCRIPTOR_DEPTH,
            });
        }
        let name = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let class_id = DescriptorStructure::read_key_length(cursor)?.to_vec();
        let fields = DescriptorStructure::read_fields(cursor, depth)?;

        Ok(DescriptorStructure {
            name,
            fields,
            class_id,
        })
    }

    fn read_fields(
        cursor: &mut PsdCursor,
        depth: usize,
    ) -> Result<HashMap<String, DescriptorField>, ImageResourcesDescriptorError> {
        let count = cursor
            .try_read_u32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let mut m = HashMap::with_capacity((count as usize).min(256));

        for _ in 0..count {
            let key = DescriptorStructure::read_key_length(cursor)?;
            let key = String::from_utf8_lossy(key).into_owned();

            m.insert(
                key,
                DescriptorStructure::read_descriptor_field(cursor, depth)?,
            );
        }

        Ok(m)
    }

    fn read_list(
        cursor: &mut PsdCursor,
        depth: usize,
    ) -> Result<Vec<DescriptorField>, ImageResourcesDescriptorError> {
        if depth >= MAX_DESCRIPTOR_DEPTH {
            return Err(ImageResourcesDescriptorError::MaxDepthExceeded {
                max_depth: MAX_DESCRIPTOR_DEPTH,
            });
        }
        let count = cursor
            .try_read_u32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let mut vec = Vec::with_capacity((count as usize).min(256));

        for _ in 0..count {
            let field = DescriptorStructure::read_descriptor_field(cursor, depth)?;
            vec.push(field);
        }

        Ok(vec)
    }

    fn read_descriptor_field(
        cursor: &mut PsdCursor,
        depth: usize,
    ) -> Result<DescriptorField, ImageResourcesDescriptorError> {
        if depth >= MAX_DESCRIPTOR_DEPTH {
            return Err(ImageResourcesDescriptorError::MaxDepthExceeded {
                max_depth: MAX_DESCRIPTOR_DEPTH,
            });
        }
        let mut os_type = [0; 4];
        os_type.copy_from_slice(
            cursor
                .try_read_4()
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?,
        );

        let r: DescriptorField = match &os_type {
            OS_TYPE_REFERENCE => {
                DescriptorField::Reference(DescriptorStructure::read_reference_structure(cursor)?)
            }
            OS_TYPE_DESCRIPTOR => DescriptorField::Descriptor(
                DescriptorStructure::read_descriptor_structure_with_depth(cursor, depth + 1)?,
            ),
            OS_TYPE_LIST => {
                DescriptorField::List(DescriptorStructure::read_list_structure(cursor, depth + 1)?)
            }
            OS_TYPE_DOUBLE => DescriptorField::Double(
                cursor
                    .try_read_f64()
                    .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?,
            ),
            OS_TYPE_UNIT_FLOAT => {
                DescriptorField::UnitFloat(DescriptorStructure::read_unit_float(cursor)?)
            }
            OS_TYPE_TEXT => DescriptorField::String(
                cursor
                    .try_read_unicode_string_padding(1)
                    .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?,
            ),
            OS_TYPE_ENUMERATED => DescriptorField::EnumeratedDescriptor(
                DescriptorStructure::read_enumerated_descriptor(cursor)?,
            ),
            OS_TYPE_LARGE_INTEGER => DescriptorField::LargeInteger(
                cursor
                    .try_read_i64()
                    .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?,
            ),
            OS_TYPE_INTEGER => DescriptorField::Integer(
                cursor
                    .try_read_i32()
                    .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?,
            ),
            OS_TYPE_BOOL => DescriptorField::Boolean(
                cursor
                    .try_read_u8()
                    .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?
                    > 0,
            ),
            OS_TYPE_GLOBAL_OBJECT => DescriptorField::Descriptor(
                DescriptorStructure::read_descriptor_structure_with_depth(cursor, depth + 1)?,
            ),
            OS_TYPE_CLASS | OS_TYPE_CLASS2 => {
                DescriptorField::Class(DescriptorStructure::read_class_structure(cursor)?)
            }
            OS_TYPE_ALIAS => {
                DescriptorField::Alias(DescriptorStructure::read_alias_structure(cursor)?)
            }
            OS_TYPE_RAW_DATA => {
                DescriptorField::RawData(DescriptorStructure::read_raw_data(cursor)?)
            }
            _ => return Err(ImageResourcesDescriptorError::InvalidTypeOS {}),
        };

        Ok(r)
    }

    fn read_reference_structure(
        cursor: &mut PsdCursor,
    ) -> Result<Vec<DescriptorField>, ImageResourcesDescriptorError> {
        let count = cursor
            .try_read_u32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let mut vec = Vec::with_capacity((count as usize).min(256));

        for _ in 0..count {
            let mut os_type = [0; 4];
            os_type.copy_from_slice(
                cursor
                    .try_read_4()
                    .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?,
            );
            vec.push(match &os_type {
                OS_TYPE_PROPERTY => {
                    DescriptorField::Property(DescriptorStructure::read_property_structure(cursor)?)
                }
                OS_TYPE_CLASS3 => {
                    DescriptorField::Class(DescriptorStructure::read_class_structure(cursor)?)
                }
                OS_TYPE_ENUMERATED_REFERENCE => DescriptorField::EnumeratedReference(
                    DescriptorStructure::read_enumerated_reference(cursor)?,
                ),
                OS_TYPE_OFFSET => {
                    DescriptorField::Offset(DescriptorStructure::read_offset_structure(cursor)?)
                }
                OS_TYPE_IDENTIFIER => DescriptorField::Identifier(
                    cursor
                        .try_read_i32()
                        .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?,
                ),
                OS_TYPE_INDEX => DescriptorField::Index(
                    cursor
                        .try_read_i32()
                        .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?,
                ),
                OS_TYPE_NAME => DescriptorField::Name(DescriptorStructure::read_name(cursor)?),
                _ => return Err(ImageResourcesDescriptorError::InvalidTypeOS {}),
            });
        }

        Ok(vec)
    }

    fn read_property_structure(
        cursor: &mut PsdCursor,
    ) -> Result<PropertyStructure, ImageResourcesDescriptorError> {
        let name = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let class_id = DescriptorStructure::read_key_length(cursor)?.to_vec();
        let key_id = DescriptorStructure::read_key_length(cursor)?.to_vec();

        Ok(PropertyStructure {
            name,
            class_id,
            key_id,
        })
    }

    fn read_unit_float(
        cursor: &mut PsdCursor,
    ) -> Result<UnitFloatStructure, ImageResourcesDescriptorError> {
        let mut unit_float = [0; 4];
        unit_float.copy_from_slice(
            cursor
                .try_read_4()
                .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?,
        );
        let value = cursor
            .try_read_f64()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

        Ok(match &unit_float {
            UNIT_FLOAT_ANGLE => UnitFloatStructure::Angle(value),
            UNIT_FLOAT_DENSITY => UnitFloatStructure::Density(value),
            UNIT_FLOAT_DISTANCE => UnitFloatStructure::Distance(value),
            UNIT_FLOAT_NONE => UnitFloatStructure::None(value),
            UNIT_FLOAT_PERCENT => UnitFloatStructure::Percent(value),
            UNIT_FLOAT_PIXELS => UnitFloatStructure::Pixels(value),
            UNIT_FLOAT_POINTS => UnitFloatStructure::Points(value),
            _ => UnitFloatStructure::None(value),
        })
    }

    fn read_class_structure(
        cursor: &mut PsdCursor,
    ) -> Result<ClassStructure, ImageResourcesDescriptorError> {
        let name = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let class_id = DescriptorStructure::read_key_length(cursor)?.to_vec();

        Ok(ClassStructure { name, class_id })
    }

    fn read_enumerated_reference(
        cursor: &mut PsdCursor,
    ) -> Result<EnumeratedReference, ImageResourcesDescriptorError> {
        let name = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let class_id = DescriptorStructure::read_key_length(cursor)?.to_vec();
        let key_id = DescriptorStructure::read_key_length(cursor)?.to_vec();
        let enum_field = DescriptorStructure::read_key_length(cursor)?.to_vec();

        Ok(EnumeratedReference {
            name,
            class_id,
            key_id,
            enum_field,
        })
    }

    fn read_offset_structure(
        cursor: &mut PsdCursor,
    ) -> Result<OffsetStructure, ImageResourcesDescriptorError> {
        let name = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let class_id = DescriptorStructure::read_key_length(cursor)?.to_vec();
        let offset = cursor
            .try_read_u32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

        Ok(OffsetStructure {
            name,
            class_id,
            offset,
        })
    }

    fn read_alias_structure(
        cursor: &mut PsdCursor,
    ) -> Result<AliasStructure, ImageResourcesDescriptorError> {
        let length = cursor
            .try_read_u32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?
            as usize;
        let data = cursor
            .try_read(length)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?
            .to_vec();

        Ok(AliasStructure { data })
    }

    fn read_list_structure(
        cursor: &mut PsdCursor,
        depth: usize,
    ) -> Result<Vec<DescriptorField>, ImageResourcesDescriptorError> {
        DescriptorStructure::read_list(cursor, depth)
    }

    fn read_enumerated_descriptor(
        cursor: &mut PsdCursor,
    ) -> Result<EnumeratedDescriptor, ImageResourcesDescriptorError> {
        let type_field = DescriptorStructure::read_key_length(cursor)?.to_vec();
        let enum_field = DescriptorStructure::read_key_length(cursor)?.to_vec();

        Ok(EnumeratedDescriptor {
            type_field,
            enum_field,
        })
    }

    fn read_raw_data(cursor: &mut PsdCursor) -> Result<Vec<u8>, ImageResourcesDescriptorError> {
        let length = cursor
            .try_read_u32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?
            as usize;
        Ok(cursor
            .try_read(length)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?
            .to_vec())
    }

    fn read_name(cursor: &mut PsdCursor) -> Result<NameStructure, ImageResourcesDescriptorError> {
        let name = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;
        let class_id = DescriptorStructure::read_key_length(cursor)?.to_vec();
        let value = cursor
            .try_read_unicode_string_padding(1)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?;

        Ok(NameStructure {
            name,
            class_id,
            value,
        })
    }

    fn read_key_length<'a>(
        cursor: &'a mut PsdCursor,
    ) -> Result<&'a [u8], ImageResourcesDescriptorError> {
        let length = cursor
            .try_read_u32()
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})?
            as usize;
        let length = if length > 0 { length } else { 4 };

        cursor
            .try_read(length)
            .map_err(|_| ImageResourcesDescriptorError::UnexpectedEof {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_nested_descriptor_bytes(nesting: usize) -> Vec<u8> {
        let mut buf = Vec::new();
        for _ in 0..nesting {
            // Unicode string name: length = 0 (4 bytes)
            buf.extend_from_slice(&0u32.to_be_bytes());
            // class_id: length = 0 -> 4-byte key "null"
            buf.extend_from_slice(&0u32.to_be_bytes());
            buf.extend_from_slice(b"null");
            // fields count = 1
            buf.extend_from_slice(&1u32.to_be_bytes());
            // field key: length = 0 -> 4-byte key "nest"
            buf.extend_from_slice(&0u32.to_be_bytes());
            buf.extend_from_slice(b"nest");
            // OS type = Objc (nested descriptor)
            buf.extend_from_slice(OS_TYPE_DESCRIPTOR);
        }
        // Leaf descriptor: 0 fields
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(b"leaf");
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf
    }

    #[test]
    fn deeply_nested_descriptor_returns_error_without_stack_overflow() {
        // 128 levels of nested Objc exceeds MAX_DESCRIPTOR_DEPTH (64) and must fail cleanly.
        let deep_bytes = build_nested_descriptor_bytes(128);
        let mut cursor = PsdCursor::new(&deep_bytes);
        let err = DescriptorStructure::read_descriptor_structure(&mut cursor)
            .expect_err("over-deep descriptor must return MaxDepthExceeded");
        assert_eq!(
            err,
            ImageResourcesDescriptorError::MaxDepthExceeded {
                max_depth: MAX_DESCRIPTOR_DEPTH
            }
        );

        // Shallow nesting (e.g. 8 levels) must still parse cleanly.
        let shallow_bytes = build_nested_descriptor_bytes(8);
        let mut shallow_cursor = PsdCursor::new(&shallow_bytes);
        let parsed = DescriptorStructure::read_descriptor_structure(&mut shallow_cursor)
            .expect("shallow descriptor must parse cleanly");
        assert_eq!(parsed.class_id, b"null");
    }

    #[test]
    fn deeply_nested_list_descriptor_returns_error_without_stack_overflow() {
        let mut buf = Vec::new();
        // Root descriptor with 1 field of type VlLs
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(b"root");
        buf.extend_from_slice(&1u32.to_be_bytes());
        buf.extend_from_slice(&0u32.to_be_bytes());
        buf.extend_from_slice(b"list");
        for _ in 0..128 {
            buf.extend_from_slice(OS_TYPE_LIST);
            buf.extend_from_slice(&1u32.to_be_bytes());
        }
        buf.extend_from_slice(OS_TYPE_INTEGER);
        buf.extend_from_slice(&7i32.to_be_bytes());

        let mut cursor = PsdCursor::new(&buf);
        let err = DescriptorStructure::read_descriptor_structure(&mut cursor)
            .expect_err("over-deep VlLs must return MaxDepthExceeded");
        assert_eq!(
            err,
            ImageResourcesDescriptorError::MaxDepthExceeded {
                max_depth: MAX_DESCRIPTOR_DEPTH
            }
        );
    }
}
