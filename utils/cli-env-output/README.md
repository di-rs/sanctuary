# cli-env-output

Format complete environment listings for `env` and `printenv`. Construct `EnvironmentListing` once with the selected delimiter, then call `write_record` for each name and value in process order. Newline-delimited listings quote names and nonempty values separately. NUL-delimited listings and the inherited `QUOTING_STYLE=literal` setting preserve all bytes.
