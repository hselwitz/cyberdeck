//! Settings > Preferences > Navigation. Cyberdeck keeps only the Sidebar
//! (`Settings::effective_tab_layout`), so it shows no Tabs / Sidebar cards; the sidebar's own
//! List options menu holds the rest, its Sort included (`opencode#67793`, `opencode#67795`).

use crate::preferences::PreferenceRow;

pub(crate) const PREFERENCES: &[PreferenceRow] = &[];
