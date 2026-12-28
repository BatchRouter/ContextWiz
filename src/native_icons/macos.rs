use std::path::Path;

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
use objc2_foundation::{NSDictionary, NSString};

pub(super) fn load(program: &Path) -> Option<egui::ColorImage> {
    autoreleasepool(|_| {
        let bundle = program
            .ancestors()
            .find(|path| path.extension().is_some_and(|ext| ext == "app"))
            .unwrap_or(program);
        if !bundle.is_absolute() {
            return None;
        }
        let path = NSString::from_str(bundle.to_str()?);
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&path);
        let data = icon.TIFFRepresentation()?;
        let bitmap = NSBitmapImageRep::imageRepWithData(&data)?;
        // An empty dictionary requests the default PNG encoder settings.
        let bytes = unsafe {
            bitmap.representationUsingType_properties(
                NSBitmapImageFileType::PNG,
                &NSDictionary::new(),
            )
        }?;
        super::png(&bytes.to_vec())
    })
}
