use serenity::utils::MessageBuilder;

pub trait EscapeMarkdown {
    /// Escape all markdown formatting from the item.
    ///
    /// ```
    /// # use craftserver::string_utils::EscapeMarkdown;
    /// let input = "Some **unwanted** markdown formatting.";
    /// let escaped = input.escape_md();
    /// assert_eq!(escaped, "Some \\*\\*unwanted\\*\\* markdown formatting.");
    /// ```
    fn escape_md(self) -> Self;
    /// Escape codeblock markdown formatting from the item
    /// by adding zero width spaces between triple backticks.
    fn escape_codeblock(self) -> Self;
}

impl EscapeMarkdown for String {
    fn escape_md(self) -> Self {
        MessageBuilder::new().push_safe(self).build()
    }
    fn escape_codeblock(self) -> Self {
        self.replace("```", "`\u{200B}``")
    }
}

pub const GREEN_CIRCLE: &str = "\u{1F7E2}";
pub const RED_CIRCLE: &str = "\u{1F534}";
