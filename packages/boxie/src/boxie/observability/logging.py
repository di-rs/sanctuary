"""Boxie-owned safe templates and process assembly."""

import os

from boxie.observability.events import EVENTS
from boxie.observability.telemetry import logging as producer
from boxie.observability.telemetry.asgi import RequestLogging as RequestLogging
from boxie.observability.telemetry.logging import LogDispatcher as LogDispatcher
from boxie.observability.telemetry.logging import LogSettings as LogSettings

# Exact trusted source templates; arguments never cross this boundary.
_ROUTES = {
    (
        "boxie.bootstrap.supervisor",
        "profile reload rejected; retaining approved profiles",
    ): "profile_reload_rejected",
    (
        "boxie.sandbox.execution.supervisor",
        "execution journal persistence failed; new execution disabled",
    ): "journal_failed",
    (
        "boxie.sandbox.execution.supervisor",
        "execution journal persistence recovered",
    ): "journal_recovered",
    (
        "boxie.sandbox.execution.supervisor",
        "sandbox reconciliation failed; retry pending: %s",
    ): "reconciliation_pending",
    (
        "boxie.dispatch.dispatcher",
        "command queue unavailable; retry pending",
    ): "command_queue_unavailable",
    (
        "boxie.dispatch.dispatcher",
        "sandbox driver failed; restart pending: %s",
    ): "driver_restarted",
    ("boxie.backup.boxes", "box backup failed; retry pending: %s"): "box_backup_pending",
    (
        "boxie.backup.boxes",
        "box backups unavailable; retry pending: %s",
    ): "box_backups_unavailable",
    ("boxie.backup.boxes", "box backups recovered"): "box_backups_recovered",
    ("boxie.dispatch.maintenance", "maintenance failed; retry pending"): "maintenance_pending",
}
_EVENTS = {
    **EVENTS,
    "profile_reload_rejected": "Profile reload rejected",
    "journal_failed": "Execution journal persistence failed",
    "journal_recovered": "Execution journal persistence recovered",
    "reconciliation_pending": "Sandbox reconciliation pending",
    "command_queue_unavailable": "Command queue unavailable",
    "driver_restarted": "Sandbox driver restarted",
    "maintenance_pending": "Maintenance pending",
    "box_backup_pending": "Box backup pending",
    "box_backups_unavailable": "Box backups unavailable",
    "box_backups_recovered": "Box backups recovered",
}


def configure_logging(settings: LogSettings) -> LogDispatcher:
    return producer.configure_logging(settings, events=_EVENTS, routes=_ROUTES)


def bootstrap_logging(settings: LogSettings) -> LogDispatcher:
    return producer.bootstrap_logging(settings, events=_EVENTS, routes=_ROUTES)


def process_logging(role: str) -> LogDispatcher:
    return bootstrap_logging(
        LogSettings(service="boxie", role=role, release=os.environ.get("BOXIE_RELEASE", "unknown"))
    )
