# cli-regex

Compile basic regular expressions over bytes for Sanctuary text tools. The translator also supports extended operators and POSIX bracket members for callers that configure their own regex builder. Unescaped extended operators are treated as literals. The capture matcher selects the longest match at the earliest byte, and can restrict a search to the start of the input. Backreferences in search patterns are outside the supported regex engine.
