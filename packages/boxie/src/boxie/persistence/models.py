"""Mapped lifecycle records; PostgreSQL constraints protect shared ownership."""

from datetime import datetime, timedelta
from typing import Any
from uuid import UUID

from sqlalchemy import (
    BigInteger,
    CheckConstraint,
    Column,
    DateTime,
    Index,
    UniqueConstraint,
    and_,
    column,
    false,
    func,
    literal,
    or_,
)
from sqlalchemy.dialects.postgresql import JSONB
from sqlmodel import Field, SQLModel, select
from sqlmodel.sql.expression import SelectOfScalar

from boxie.domain.models import Principal, SupervisorIdentity

# Loop device minors stop at 2**20 - 1. The low ones belong to the host.
MIN_DEVICE, MAX_DEVICE = 1024, 2**20 - 1


class Artifact(SQLModel, table=True):
    __tablename__ = "artifacts"
    __table_args__ = (
        CheckConstraint(column("digest").regexp_match("^[a-f0-9]{64}$"), name="artifact_digest"),
        CheckConstraint(column("expanded_bytes") >= 0, name="artifact_expanded_bytes"),
        Index(
            "artifact_retained_usage",
            "consumer_id",
            "expanded_bytes",
            postgresql_where=column("collected_at").is_(None),
        ),
    )

    id: UUID = Field(primary_key=True)
    consumer_id: str
    digest: str
    storage_id: UUID = Field(unique=True)
    expanded_bytes: int | None = Field(default=None, sa_type=BigInteger)
    retired: bool = Field(default=False, sa_column_kwargs={"server_default": false()})
    collection_pending: bool = Field(default=False, sa_column_kwargs={"server_default": false()})
    collected_at: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))
    created_at: datetime = Field(
        default=None,
        nullable=False,
        sa_type=DateTime(timezone=True),
        sa_column_kwargs={"server_default": func.clock_timestamp()},
    )


class ArtifactUpload(SQLModel, table=True):
    __tablename__ = "artifact_uploads"
    __table_args__ = (
        CheckConstraint(column("reserved_bytes") > 0, name="artifact_upload_reserved_bytes"),
    )

    storage_id: UUID = Field(primary_key=True)
    consumer_id: str
    reserved_bytes: int = Field(sa_type=BigInteger)
    created_at: datetime = Field(
        default=None,
        nullable=False,
        sa_type=DateTime(timezone=True),
        sa_column_kwargs={"server_default": func.clock_timestamp()},
    )
    retry_after: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))


class Sandbox(SQLModel, table=True):
    __tablename__ = "sandboxes"
    __table_args__ = (
        UniqueConstraint("consumer_id", "idempotency_key"),
        CheckConstraint(column("generation") > 0, name="sandbox_generation"),
        CheckConstraint(column("reserved_result_bytes") >= 0, name="sandbox_result_bytes"),
        Index(
            "sandbox_result_reservations",
            "consumer_id",
            "reserved_result_bytes",
            postgresql_where=column("reserved_result_bytes") > 0,
        ),
        CheckConstraint(
            column("provisioning_outcome").in_(["ready", "failed", "stopped"]),
            name="sandbox_provisioning_outcome",
        ),
        Index(
            "sandbox_cleanup_pending",
            "cleanup_pending_since",
            postgresql_where=column("cleanup_pending"),
        ),
        CheckConstraint(
            column("state").in_(
                ["accepted", "provisioning", "ready", "terminating", "terminated", "failed"]
            ),
            name="sandbox_state",
        ),
        CheckConstraint(
            and_(
                column("absolute_deadline") > column("accepted_at"),
                column("absolute_deadline") <= column("accepted_at") + timedelta(hours=1),
            ),
            name="sandbox_deadline",
        ),
        CheckConstraint(
            or_(
                column("cleaned_at").is_(None),
                and_(~column("cleanup_pending"), column("state").in_(["terminated", "failed"])),
            ),
            name="sandbox_cleaned",
        ),
    )

    id: UUID = Field(primary_key=True)
    consumer_id: str
    idempotency_key: str
    creation_request_id: UUID | None = None
    stop_request_id: UUID | None = None
    request_hash: str
    spec: dict[str, Any] = Field(sa_column=Column(JSONB, nullable=False))
    snapshot: dict[str, Any] = Field(sa_column=Column(JSONB, nullable=False))
    reserved_result_bytes: int = Field(
        default=0, sa_type=BigInteger, sa_column_kwargs={"server_default": literal(0)}
    )
    installation_id: UUID
    host_id: str
    generation: int = Field(
        default=1, sa_type=BigInteger, sa_column_kwargs={"server_default": literal(1)}
    )
    supervisor_boot_id: UUID | None = None
    accepted_at: datetime = Field(sa_type=DateTime(timezone=True))
    absolute_deadline: datetime = Field(sa_type=DateTime(timezone=True))
    desired_stop: bool = Field(default=False, sa_column_kwargs={"server_default": false()})
    reason: str | None = None
    state: str = Field(default="accepted", sa_column_kwargs={"server_default": literal("accepted")})
    cleanup_pending: bool = Field(default=False, sa_column_kwargs={"server_default": false()})
    cleaned_at: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))
    provisioning_outcome: str | None = None
    cleanup_pending_since: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))


def select_owned_sandbox_for_update(
    sandbox_id: UUID, principal: Principal, identity: SupervisorIdentity, generation: int
) -> SelectOfScalar[Sandbox]:
    return (
        select(Sandbox)
        .where(
            Sandbox.id == sandbox_id,
            Sandbox.consumer_id == principal.consumer_id,
            Sandbox.installation_id == identity.installation_id,
            Sandbox.host_id == identity.host_id,
            Sandbox.generation == generation,
        )
        .with_for_update()
    )


class Job(SQLModel, table=True):
    """The owner/key receipt outlives sandbox metadata and the result bytes."""

    __tablename__ = "jobs"
    __table_args__ = (
        UniqueConstraint("consumer_id", "idempotency_key"),
        CheckConstraint(
            column("state").in_(
                [
                    "queued",
                    "starting",
                    "running",
                    "succeeded",
                    "failed",
                    "not_started",
                    "outcome_unknown",
                ]
            ),
            name="job_state",
        ),
    )

    id: UUID = Field(primary_key=True)
    consumer_id: str
    idempotency_key: str
    request_hash: str
    state: str = "queued"
    authorized_boot: UUID | None = None


class JobResult(SQLModel, table=True):
    __tablename__ = "job_results"

    sandbox_id: UUID = Field(primary_key=True, foreign_key="sandboxes.id", ondelete="CASCADE")
    exit_code: int
    stdout: bytes = Field(repr=False)
    stderr: bytes = Field(repr=False)
    truncated: bool
    files: bytes | None = Field(default=None, repr=False)
    files_omitted: bool = Field(default=False, sa_column_kwargs={"server_default": false()})
    # A dry run's changes: a kind letter and a path each, ended by a zero byte.
    changes: bytes | None = Field(default=None, repr=False)
    changes_omitted: bool = Field(default=False, sa_column_kwargs={"server_default": false()})


class CapacitySlot(SQLModel, table=True):
    __tablename__ = "capacity_slots"
    __table_args__ = (CheckConstraint(column("slot") > 0, name="capacity_range"),)

    slot: int = Field(primary_key=True)
    sandbox_id: UUID | None = Field(
        default=None, foreign_key="sandboxes.id", ondelete="RESTRICT", unique=True
    )


class SandboxArtifactRef(SQLModel, table=True):
    __tablename__ = "sandbox_artifact_refs"
    __table_args__ = (Index("artifact_references", "artifact_id"),)

    sandbox_id: UUID = Field(primary_key=True, foreign_key="sandboxes.id", ondelete="RESTRICT")
    artifact_id: UUID = Field(foreign_key="artifacts.id", ondelete="RESTRICT")


class Box(SQLModel, table=True):
    """A saved workspace. Its loop device number is its own until its files are deleted."""

    __tablename__ = "boxes"
    __table_args__ = (
        UniqueConstraint("consumer_id", "idempotency_key"),
        CheckConstraint(column("workspace_bytes") > 0, name="box_workspace_bytes"),
        CheckConstraint(column("device").between(MIN_DEVICE, MAX_DEVICE), name="box_device"),
        CheckConstraint(
            or_(column("collected_at").is_(None), column("deleting")), name="box_collected"
        ),
    )

    id: UUID = Field(primary_key=True)
    consumer_id: str
    idempotency_key: str
    workspace_bytes: int = Field(sa_type=BigInteger)
    device: int = Field(unique=True)
    initialized: bool = Field(default=False, sa_column_kwargs={"server_default": false()})
    deleting: bool = Field(default=False, sa_column_kwargs={"server_default": false()})
    created_at: datetime = Field(
        default=None,
        nullable=False,
        sa_type=DateTime(timezone=True),
        sa_column_kwargs={"server_default": func.clock_timestamp()},
    )
    last_used_at: datetime = Field(
        default=None,
        nullable=False,
        sa_type=DateTime(timezone=True),
        sa_column_kwargs={"server_default": func.clock_timestamp()},
    )
    collected_at: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))
    # Set before the first copy starts, so a deletion always knows that copies may exist.
    copied: bool = Field(default=False, sa_column_kwargs={"server_default": false()})
    backed_up_at: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))
    restored_from: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))


class BoxRun(SQLModel, table=True):
    """The one sandbox using a box, held until Docker confirms the container is gone."""

    __tablename__ = "box_runs"

    sandbox_id: UUID = Field(primary_key=True, foreign_key="sandboxes.id", ondelete="RESTRICT")
    box_id: UUID = Field(foreign_key="boxes.id", ondelete="RESTRICT", unique=True)


class BoxCopy(SQLModel, table=True):
    """A dry run's copy of its box. It counts as storage until its files are deleted."""

    __tablename__ = "box_copies"
    __table_args__ = (
        CheckConstraint(column("device").between(MIN_DEVICE, MAX_DEVICE), name="box_copy_device"),
    )

    # The sandbox's own record can expire while Docker still refuses to let go of the copy.
    sandbox_id: UUID = Field(primary_key=True)
    workspace_bytes: int = Field(sa_type=BigInteger)
    device: int = Field(unique=True)


class Outbox(SQLModel, table=True):
    __tablename__ = "outbox"
    __table_args__ = (
        CheckConstraint(column("kind").in_(["start", "stop"]), name="outbox_kind"),
        Index("outbox_pending", "created_at", postgresql_where=column("delivered_at").is_(None)),
    )

    id: UUID = Field(primary_key=True)
    deduplication_key: str = Field(unique=True)
    sandbox_id: UUID = Field(foreign_key="sandboxes.id", ondelete="RESTRICT")
    kind: str
    request_id: UUID | None = None
    created_at: datetime = Field(
        default=None,
        nullable=False,
        sa_type=DateTime(timezone=True),
        sa_column_kwargs={"server_default": func.clock_timestamp()},
    )
    delivered_at: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))


class SupervisorObservationRecord(SQLModel, table=True):
    __tablename__ = "supervisor_observations"
    __table_args__ = (
        CheckConstraint(column("event_version") > 0, name="observation_version"),
        CheckConstraint(
            or_(
                ~column("removal_confirmed"),
                and_(~column("resource_present"), ~column("cleanup_pending")),
            ),
            name="observation_removal",
        ),
    )

    sandbox_id: UUID = Field(primary_key=True, foreign_key="sandboxes.id", ondelete="RESTRICT")
    generation: int = Field(sa_type=BigInteger)
    boot_id: UUID
    event_version: int = Field(sa_type=BigInteger)
    observed_at: datetime = Field(sa_type=DateTime(timezone=True))
    ready_at: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))
    last_input_at: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))
    disconnected_at: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))
    resource_present: bool
    removal_confirmed: bool = Field(default=False, sa_column_kwargs={"server_default": false()})
    cleanup_pending: bool = Field(default=False, sa_column_kwargs={"server_default": false()})
    attachment_epoch: int = Field(
        default=0, sa_type=BigInteger, sa_column_kwargs={"server_default": literal(0)}
    )
    absolute_deadline: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))
    control_lease_until: datetime | None = Field(default=None, sa_type=DateTime(timezone=True))
    container_id: str | None = None
