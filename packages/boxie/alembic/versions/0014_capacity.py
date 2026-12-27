"""Let the supervisor's configuration decide how many sandboxes run at once."""

import sqlalchemy as sa
from alembic import op
from sqlalchemy.dialects import postgresql

revision = "0014_capacity"
down_revision = "0013_dry_runs"
branch_labels = None
depends_on = None


def upgrade() -> None:
    op.drop_constraint("capacity_range", "capacity_slots", type_="check")
    op.create_check_constraint("capacity_range", "capacity_slots", sa.column("slot") > 0)


def downgrade() -> None:
    slots = sa.table("capacity_slots", sa.column("slot"), sa.column("sandbox_id"))
    op.execute(slots.delete().where(slots.c.slot > 8, slots.c.sandbox_id.is_(None)))
    # The previous release never adds slots, so return the ones a lower setting removed.
    op.execute(
        postgresql.insert(slots)
        .values([{"slot": slot} for slot in range(1, 9)])
        .on_conflict_do_nothing()
    )
    op.drop_constraint("capacity_range", "capacity_slots", type_="check")
    op.create_check_constraint("capacity_range", "capacity_slots", sa.column("slot").between(1, 8))
