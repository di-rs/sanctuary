"""Retain the files a job saved beside its output, under the same reservation and expiry."""

import sqlalchemy as sa
from alembic import op

revision = "0011_job_files"
down_revision = "0010_artifact_orphan_retry"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.add_column("job_results", sa.Column("files", sa.LargeBinary()))
    op.add_column(
        "job_results",
        sa.Column("files_omitted", sa.Boolean(), nullable=False, server_default=sa.false()),
    )


def downgrade() -> None:
    sandboxes = sa.table("sandboxes", sa.column("id"), sa.column("reserved_result_bytes"))
    results = sa.table(
        "job_results",
        sa.column("sandbox_id"),
        sa.column("stdout"),
        sa.column("stderr"),
        sa.column("files"),
    )
    op.execute(
        sandboxes.update()
        .where(sandboxes.c.id == results.c.sandbox_id, results.c.files.is_not(None))
        .values(
            reserved_result_bytes=sa.func.octet_length(results.c.stdout)
            + sa.func.octet_length(results.c.stderr)
        )
    )
    op.drop_column("job_results", "files_omitted")
    op.drop_column("job_results", "files")
