"""Record which state of a box is safe away from its host."""

import sqlalchemy as sa
from alembic import op

revision = "0015_box_backups"
down_revision = "0014_capacity"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.add_column(
        "boxes", sa.Column("copied", sa.Boolean(), nullable=False, server_default=sa.false())
    )
    op.add_column("boxes", sa.Column("backed_up_at", sa.DateTime(timezone=True)))
    op.add_column("boxes", sa.Column("restored_from", sa.DateTime(timezone=True)))


def downgrade() -> None:
    op.drop_column("boxes", "restored_from")
    op.drop_column("boxes", "backed_up_at")
    op.drop_column("boxes", "copied")
