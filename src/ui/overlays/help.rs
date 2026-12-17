use ratatui::Frame;

pub(crate) fn draw_help(frame: &mut Frame, scroll: &mut usize) -> usize {
    let keys = "+ Up/Down, k/j    Select a theme
 PgUp/PgDn       Move a page
 g / G           Go to top / bottom
 /               Search themes (Esc clears the filter)
 Tab             Switch list and preview in narrow terminals
 Space           Refresh the selected theme's preview
 p               Open the immersive preview
 < / >           Scroll preview left / right
 - / =           Simulate more / fewer columns
 0               Reset simulated columns

 Enter           Review and apply the selected theme
 e               Edit the selected theme in your editor
 u / U           Review undo / soft revert
 Ctrl+U          Review hard revert
 f / F           Toggle favourite / favourites view
 R               Show recently viewed themes
 x               Select a random theme
 r               Retry or refresh the catalogue
 n / N           Dismiss the Nerd Font warning

 In immersive preview
 Enter           Run a simulated command (type help for commands)
 Ctrl+A          Review the theme
 Esc             Return to the browser

 In dialogs
 Up/Down, wheel  Scroll one line
 PgUp/PgDn       Scroll one page
 Home/End        Go to the first / last page

 > selected   A applied   F favourite   ! unavailable offline
 ?               Open or close Help
 q               Quit from the browser
 Ctrl+C          Quit from any mode";

    super::dialog(
        frame,
        " Help ",
        keys.lines(),
        " Esc: close   Up/Down: scroll",
        scroll,
    )
}
