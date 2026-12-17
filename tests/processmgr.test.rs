use super::audiocontrol::AudioControlUi;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_layout_for_one_process() {
        let layout = ProcessManager::compute_tray_layout(1);
        assert_eq!(layout.columns, 1);
        assert_eq!(layout.rows, 1);
        assert_eq!(layout.width, 60);
        assert_eq!(layout.height, 245);
    }

    #[test]
    fn caps_layout_at_four_columns() {
        let layout = ProcessManager::compute_tray_layout(20);
        assert_eq!(layout.columns, 4);
        assert_eq!(layout.rows, 5);
    }

    #[test]
    fn preserves_scroll_position_within_range() {
        let range = ProcessManager::compute_scroll_range(500, 200, 250);
        assert_eq!(range.position, 250);

        let range = ProcessManager::compute_scroll_range(100, 150, 20);
        assert_eq!(range.position, 0);
    }

    #[test]
    fn popup_uses_taskbar_top_and_right_edges() {
        let popup = ProcessManager::compute_popup_position(0, 800, 1920, 900, 300, 200).unwrap();
        assert_eq!(popup.x, 1620);
        assert_eq!(popup.y, 600);
    }
}
