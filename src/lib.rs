//! JOONS 3.0 - JOONS Phone 261218
//!
//! Browser control, computer control, and screenshots in one
//! module. Every pure open-source program is exposed as its own
//! tool and called as-is: no merging, no ranking, no custom
//! judgment code. State-changing tools require user approval
//! (confirm=true). A missing program errors by name.

pub mod mcp;
pub mod tools;

pub const PRODUCT: &str = "JOONS 3.0";
pub const MODULE: &str = "JOONS Phone 261218";
pub const REVISION: &str = "261218";
pub const SCHEMA_VERSION: u32 = 1;
pub const BUILD_COMMIT: &str = env!("JOONS_BUILD_COMMIT");
