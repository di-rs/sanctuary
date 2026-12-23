# Boxie and Temporal

Temporal runs beside Boxie in the same [Compose file](../../../infra/compose.yml). Boxie uses its namespace for sandbox lifecycle and maintenance work. The Boxie namespace job creates or verifies the namespace with seven-day workflow retention before starting the API and supervisor.

## Trust and private transport

The frontend and internode connections require valid client certificates from the installation CA. The API and the supervisor mount different leaf identities. The namespace job uses the supervisor's. Its client checks the server name against the trusted CA. The [setup script](../../../infra/stack/setup.sh) writes the Temporal address and expected server name into each process's configuration.

The persistence server and schema tools use a private PostgreSQL login that owns the `temporal` and `temporal_visibility` databases. Boxie's login cannot open them.
