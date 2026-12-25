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


class BoxList(WireModel):
    boxes: list[BoxView]
