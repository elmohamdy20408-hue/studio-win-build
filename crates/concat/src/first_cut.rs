// SPDX-License-Identifier: AGPL-3.0-or-later
//! Visible assembly order, including all selected sources rather than six names.
use concat_project::model::MediaItem;

pub fn source_listing(items: &[&MediaItem]) -> String {
    items
        .iter()
        .enumerate()
        .map(|(index, media)| {
            format!(
                "{}. {} | {}",
                index + 1,
                media.id,
                media.name.replace(['\n', '\r'], " ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn listing_preserves_all_two_hundred_in_bin_order_without_fake_lines() {
        let items: Vec<_> = (1..=200)
            .map(|i| MediaItem {
                id: format!("m{i}"),
                name: format!("Camera {i}\nname.mp4"),
                ..Default::default()
            })
            .collect();
        let refs: Vec<_> = items.iter().collect();
        let text = source_listing(&refs);
        assert_eq!(text.lines().count(), 200);
        assert_eq!(text.lines().next(), Some("1. m1 | Camera 1 name.mp4"));
        assert_eq!(text.lines().last(), Some("200. m200 | Camera 200 name.mp4"));
        assert!(source_listing(&[]).is_empty());
    }
}
