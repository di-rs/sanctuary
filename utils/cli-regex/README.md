# cli-regex

Compile basic regular expressions over bytes for Sanctuary text tools. The translator also supports extended operators and POSIX bracket members for callers that configure their own regex builder. Sed decodes control-byte escapes such as `\t` and hexadecimal byte escapes in bracket expressions with either basic or extended operators. The basic parser used by csplit retains literal bracket members. Unescaped extended operators are treated as literals. Backreferences in search patterns are outside the supported regex engine.
