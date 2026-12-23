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
    op.drop_column("job_results", "files_omitted")
    op.drop_column("job_results", "files")
