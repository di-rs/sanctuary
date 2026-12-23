# Observe Boxie

Read the service logs with `sdev boxie logs` locally, or with
`docker compose -p sanctuary logs` on a server. Both processes write bounded JSON
events. A request ID correlates a gateway request with Boxie's events. Script
output and credentials are not logged.

No monitoring service is deployed. Boxie keeps the interfaces for one: private
Prometheus listeners expose request, admission and lifecycle metrics, and both
processes export traces and logs when an OTLP endpoint is set in their
environment. The [metric definitions](../src/boxie/observability/metrics.py) and
[event catalog](../src/boxie/observability/events.py) identify the process that
produces each signal.
