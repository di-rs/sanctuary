"""Give a dry run a throwaway copy of its box and keep the changes it reported."""

import sqlalchemy as sa
from alembic import op

revision = "0013_dry_runs"
down_revision = "0012_boxes"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.add_column("box_runs", sa.Column("scratch_device", sa.Integer()))
    op.create_unique_constraint("box_runs_scratch_device_key", "box_runs", ["scratch_device"])
    op.create_check_constraint(
        "box_run_scratch_device", "box_runs", sa.column("scratch_device").between(1024, 1048575)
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
    op.drop_constraint("box_run_scratch_device", "box_runs", type_="check")
    op.drop_constraint("box_runs_scratch_device_key", "box_runs", type_="unique")
    op.drop_column("box_runs", "scratch_device")
