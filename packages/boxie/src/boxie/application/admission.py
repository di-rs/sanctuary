"""Admission dependencies; deployment composition injects the concrete adapters."""

from collections.abc import Awaitable, Callable, Mapping
from types import MappingProxyType
from typing import Annotated, Self

from pydantic import BaseModel, ConfigDict, Field, field_validator, model_validator

from boxie.contracts.boxes import MIN_WORKSPACE_BYTES
from boxie.contracts.common import ConsumerId, Positive

Workspace = Annotated[int, Field(strict=True, ge=MIN_WORKSPACE_BYTES, multiple_of=4096)]
DependencyCheck = Callable[[], Awaitable[bool]]
# The supervisor journals at most 128 sandboxes, including recently finished ones.
MAX_CAPACITY = 64


class AdmissionReadiness(BaseModel):
    model_config = ConfigDict(frozen=True, extra="forbid", hide_input_in_errors=True)

    oldest_command_seconds: int = Field(default=30, gt=0)
    max_backlog: int = Field(default=100, gt=0)
    dependency_timeout_seconds: float = Field(default=5, gt=0, allow_inf_nan=False)


class BoxPolicy(BaseModel):
    """Operator budgets for saved workspaces, which reserve their full size on disk."""

    model_config = ConfigDict(frozen=True, extra="forbid", hide_input_in_errors=True)

    default_bytes: Workspace = 1024**3
    maximum_bytes: Workspace = 4 * 1024**3
    consumer_bytes: Positive = 8 * 1024**3
    total_bytes: Positive = 16 * 1024**3

    @model_validator(mode="after")
    def default_fits(self) -> Self:
        if self.default_bytes > self.maximum_bytes:
            raise ValueError("default box size exceeds the maximum")
        return self


class JobPolicy(BaseModel):
    model_config = ConfigDict(frozen=True, extra="forbid", hide_input_in_errors=True)

    profile_grants: Mapping[
        ConsumerId, frozenset[Annotated[str, Field(min_length=1, max_length=128)]]
    ] = Field(default_factory=dict, validate_default=True)
    consumer_result_bytes: Positive = 256 * 1024 * 1024
    total_result_bytes: Positive = 1024 * 1024 * 1024
    consumer_downloads: Positive = 2
    total_downloads: Positive = 4
    # Small installations may reserve the first slots for a trusted consumer.
    # Other installations continue to share the complete pool.
    priority_consumers: frozenset[ConsumerId] = frozenset()
    reserved_slots: int = Field(default=0, ge=0, lt=MAX_CAPACITY)
    per_consumer_slots: int | None = Field(default=None, ge=1, le=MAX_CAPACITY)

    @field_validator("profile_grants")
    @classmethod
    def freeze_grants(cls, value: Mapping[str, frozenset[str]]) -> Mapping[str, frozenset[str]]:
        return MappingProxyType(dict(value))
