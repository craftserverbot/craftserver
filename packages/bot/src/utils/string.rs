use serenity::utils::MessageBuilder;

pub trait EscapeMarkdown {
    type Output;
    /// Escape all markdown formatting from the item.
    ///
    /// ```
    /// # use craftserver::utils::string::EscapeMarkdown;
    /// let input = "Some **unwanted** markdown formatting.";
    /// let escaped = input.escape_md();
    /// assert_eq!(escaped, "Some \\*\\*unwanted\\*\\* markdown formatting.");
    /// ```
    fn escape_md(&self) -> Self::Output;
    /// Escape codeblock markdown formatting from the item
    /// by adding zero width spaces between triple backticks.
    fn escape_codeblock(&self) -> Self::Output;
}

impl EscapeMarkdown for str {
    type Output = String;
    fn escape_md(&self) -> Self::Output {
        MessageBuilder::new().push_safe(self).build()
    }
    fn escape_codeblock(&self) -> Self::Output {
        self.replace("```", "`\u{200B}``")
    }
}

pub trait Utf8Truncate {
    fn utf8_truncate(&mut self, max_length: usize);
}

impl Utf8Truncate for String {
    fn utf8_truncate(&mut self, max_length: usize) {
        // adapted from https://gist.github.com/dginev/f6da5e94335d545e0a7b
        let mut utf8_maxsize = self.len();
        if utf8_maxsize >= max_length {
            // add space for the elipsis
            utf8_maxsize -= 1;
            {
                let mut char_iter = self.char_indices();
                while utf8_maxsize >= max_length {
                    utf8_maxsize = match char_iter.next_back() {
                        Some((index, _)) => index,
                        _ => 0,
                    };
                }
            } // Extra {} wrap to limit the immutable borrow of char_indices()
            self.truncate(utf8_maxsize);
            *self += "\u{2026}"; // ... character
        }
    }
}

pub const GREEN_CIRCLE: &str = "\u{1F7E2}";
pub const RED_CIRCLE: &str = "\u{1F534}";
