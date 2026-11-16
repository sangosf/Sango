//! Applies a patch's `[rom_overrides]` on top of a game's own assets.
//!
//! The schema itself lives in `tango_patch::Overrides` (it's part of the
//! package format, and the bundler validates it at pack time). This
//! module is only the runtime layering.

use tango_patch::overrides::ChipOverride;

pub struct OverridenAssets {
    assets: Box<dyn crate::rom::Assets + Send + Sync>,
    overrides: tango_patch::Overrides,
}

impl OverridenAssets {
    pub fn new(assets: Box<dyn crate::rom::Assets + Send + Sync>, overrides: tango_patch::Overrides) -> Self {
        Self { assets, overrides }
    }
}

pub struct OverridenChip<'a> {
    chip: Box<dyn crate::rom::Chip + 'a>,
    id: usize,
    overrides: Option<&'a Vec<ChipOverride>>,
}

impl<'a> crate::rom::Chip for OverridenChip<'a> {
    fn name(&self) -> Option<String> {
        self.overrides
            .and_then(|v| v.get(self.id).and_then(|v| v.name.clone()))
            .or_else(|| self.chip.name())
    }
    fn description(&self) -> Option<String> {
        self.overrides
            .and_then(|v| v.get(self.id).and_then(|v| v.description.clone()))
            .or_else(|| self.chip.description())
    }
    fn icon(&self) -> image::RgbaImage {
        self.chip.icon()
    }
    fn image(&self) -> image::RgbaImage {
        self.chip.image()
    }
    fn codes(&self) -> Vec<char> {
        self.chip.codes()
    }
    fn element(&self) -> usize {
        self.chip.element()
    }
    fn class(&self) -> crate::rom::ChipClass {
        self.chip.class()
    }
    fn dark(&self) -> bool {
        self.chip.dark()
    }
    fn mb(&self) -> u8 {
        self.chip.mb()
    }
    fn attack_power(&self) -> u32 {
        self.chip.attack_power()
    }
    fn library_sort_order(&self) -> Option<usize> {
        self.chip.library_sort_order()
    }
    fn library_name_order(&self) -> Option<usize> {
        self.chip.library_name_order()
    }
    fn library_color(&self) -> usize {
        self.chip.library_color()
    }
    fn standard_color(&self) -> Option<crate::rom::StandardColor> {
        self.chip.standard_color()
    }
    fn library_attack(&self) -> u32 {
        self.chip.library_attack()
    }
}

impl crate::rom::Assets for OverridenAssets {
    fn chip_is_legal(&self, id: usize) -> bool {
        chip_is_legal_with_override(
            self.assets.chip_is_legal(id),
            self.overrides.legal_chip_ranges.as_deref(),
            id,
        )
    }

    fn chip<'a>(&'a self, id: usize) -> Option<Box<dyn crate::rom::Chip + 'a>> {
        self.assets.chip(id).map(|chip| {
            Box::new(OverridenChip {
                chip,
                id,
                overrides: self.overrides.chips.as_ref(),
            }) as Box<dyn crate::rom::Chip + 'a>
        })
    }
    fn num_chips(&self) -> usize {
        self.assets.num_chips()
    }
    fn element_icon(&self, id: usize) -> Option<image::RgbaImage> {
        self.assets.element_icon(id)
    }
    fn chip_marks(&self, id: usize) -> Vec<image::RgbaImage> {
        self.assets.chip_marks(id)
    }
    fn chips_have_mb(&self) -> bool {
        self.assets.chips_have_mb()
    }
    fn chips_are_cards(&self) -> bool {
        self.assets.chips_are_cards()
    }
    fn regular_chip_label(&self) -> &'static str {
        self.assets.regular_chip_label()
    }
    fn underlying_any(&self) -> &dyn std::any::Any {
        // Game-specific UIs downcast through this to the game's own
        // assets. Only name-override-able
        // entities live on the shared trait, so skipping this layer
        // loses nothing a patch could have overridden.
        self.assets.underlying_any()
    }
}

fn chip_is_legal_with_override(base_legal: bool, ranges: Option<&[[usize; 2]]>, id: usize) -> bool {
    ranges.map_or(base_legal, |ranges| {
        ranges.iter().any(|[start, end]| *start <= id && id <= *end)
    })
}

#[cfg(test)]
mod legal_chip_tests {
    use super::chip_is_legal_with_override;

    #[test]
    fn patch_ranges_replace_the_base_answer_including_when_empty() {
        assert!(chip_is_legal_with_override(true, None, 2));
        assert!(!chip_is_legal_with_override(true, Some(&[[7, 9]]), 2));
        assert!(chip_is_legal_with_override(false, Some(&[[7, 9]]), 8));
        assert!(!chip_is_legal_with_override(true, Some(&[]), 2));
    }
}
