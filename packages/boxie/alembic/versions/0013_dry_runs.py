"""Give a dry run a throwaway copy of its box and keep the changes it reported."""

import sqlalchemy as sa
from alembic import op

revision = "0013_dry_runs"
down_revision = "0012_boxes"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.create_table(
        "box_copies",
        sa.Column("sandbox_id", sa.Uuid(), primary_key=True),
        sa.Column("workspace_bytes", sa.BigInteger(), nullable=False),
        sa.Column("device", sa.Integer(), nullable=False),
        sa.UniqueConstraint("device"),
        sa.CheckConstraint(sa.column("device").between(1024, 1048575), name="box_copy_device"),
    )
    op.add_column("job_results", sa.Column("changes", sa.LargeBinary()))
    op.add_column(
        "job_results",
        sa.Column("changes_omitted", sa.Boolean(), nullable=False, server_default=sa.false()),
    )


def downgrade() -> None:
    sandboxes = sa.table("sandboxes", sa.column("id"), sa.column("reserved_result_bytes"))
    results = sa.table("job_results", sa.column("sandbox_id"), sa.column("changes"))
    op.execute(
        sandboxes.update()
        .where(sandboxes.c.id == results.c.sandbox_id, results.c.changes.is_not(None))
        .values(
            reserved_result_bytes=sandboxes.c.reserved_result_bytes
            - sa.func.octet_length(results.c.changes)
        )
    )
    op.drop_column("job_results", "changes_omitted")
    op.drop_column("job_results", "changes")
    op.drop_table("box_copies")
