"""Saved boxes: a workspace that outlives the runs using it."""

from datetime import datetime
from typing import Annotated
from uuid import UUID

from pydantic import Field

from boxie.contracts.common import WireModel

MIN_WORKSPACE_BYTES = 16 * 1024 * 1024


class CreateBox(WireModel):
    workspace_bytes: (
        Annotated[int, Field(strict=True, ge=MIN_WORKSPACE_BYTES, multiple_of=4096)] | None
    ) = None


class BoxView(WireModel):
    id: UUID
    workspace_bytes: int
    created_at: datetime
    last_used_at: datetime
    run_id: UUID | None
    # The box's files are safe away from its host if this is not older than last_used_at.
    backed_up_at: datetime | None = None
    # After a lost disk: changes made after this time are gone.
    restored_from: datetime | None = None


class BoxList(WireModel):
    boxes: list[BoxView]
