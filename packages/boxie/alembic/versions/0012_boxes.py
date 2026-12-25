"""Give a consumer saved workspaces, each used by at most one sandbox at a time."""

import sqlalchemy as sa
from alembic import op

revision = "0012_boxes"
down_revision = "0011_job_files"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "boxes",
        sa.Column("id", sa.Uuid(), primary_key=True),
        sa.Column("consumer_id", sa.String(), nullable=False),
        sa.Column("idempotency_key", sa.String(), nullable=False),
        sa.Column("workspace_bytes", sa.BigInteger(), nullable=False),
        sa.Column("device", sa.Integer(), nullable=False),
        sa.Column("initialized", sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column("deleting", sa.Boolean(), nullable=False, server_default=sa.false()),
        sa.Column(
            "created_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.clock_timestamp(),
        ),
        sa.Column(
            "last_used_at",
            sa.DateTime(timezone=True),
            nullable=False,
            server_default=sa.func.clock_timestamp(),
        ),
        sa.Column("collected_at", sa.DateTime(timezone=True)),
        sa.UniqueConstraint("consumer_id", "idempotency_key"),
        sa.UniqueConstraint("device"),
        sa.CheckConstraint(sa.column("workspace_bytes") > 0, name="box_workspace_bytes"),
        sa.CheckConstraint(sa.column("device").between(1024, 1048575), name="box_device"),
        sa.CheckConstraint(
            sa.or_(sa.column("collected_at").is_(None), sa.column("deleting")),
            name="box_collected",
        ),
    )
    op.create_table(
        "box_runs",
        sa.Column(
            "sandbox_id",
            sa.Uuid(),
            sa.ForeignKey("sandboxes.id", ondelete="RESTRICT"),
            primary_key=True,
        ),
        sa.Column(
            "box_id", sa.Uuid(), sa.ForeignKey("boxes.id", ondelete="RESTRICT"), nullable=False
        ),
        sa.UniqueConstraint("box_id"),
    )


def downgrade() -> None:
    op.drop_table("box_runs")
    op.drop_table("boxes")
