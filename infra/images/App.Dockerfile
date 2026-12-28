FROM ghcr.io/astral-sh/uv:0.14.0@sha256:63f073253f2826c7776cfd6072c08003422c4ada0ed87c7edc734ad2358f2c7f AS uv
FROM node:26-bookworm-slim@sha256:91800df00693b328158b9ed5ed77eb28d63afdba500fed37789eed57dc17e214 AS frontend
WORKDIR /web
COPY tools/cli-playground/frontend/ ./
RUN npm install --global pnpm@12.29.0 && pnpm install --frozen-lockfile && pnpm build

FROM python:3.15-slim-trixie@sha256:b70a7fb3e60ceaf202ec9643be7d05cfddd334840ec58c54cda64242d743e41d AS source
COPY --from=uv /uv /usr/local/bin/uv
WORKDIR /src
COPY . .
ARG PACKAGE
RUN uv export --locked --package "${PACKAGE}" --extra telemetry --no-dev --no-emit-workspace --format requirements-txt > /tmp/dependencies && \
    uv venv /app && uv pip install --python /app/bin/python --require-hashes -r /tmp/dependencies
FROM source AS boxie-build
RUN uv pip install --python /app/bin/python --no-deps ./packages/boxie
FROM source AS playground-build
COPY --from=frontend /src/cli_playground/static/ tools/cli-playground/src/cli_playground/static/
RUN uv pip install --python /app/bin/python --no-deps ./tools/cli-playground

FROM python:3.15-slim-trixie@sha256:b70a7fb3e60ceaf202ec9643be7d05cfddd334840ec58c54cda64242d743e41d AS runtime
ENV PATH=/app/bin:/usr/local/bin:/usr/sbin:/usr/bin:/bin PYTHONDONTWRITEBYTECODE=1 PYTHONUNBUFFERED=1
FROM restic/restic:0.20.0@sha256:93999df80d4ac6cb148e82d2ef1fe6a81996f17ff535e772723538211b31555a AS restic
FROM runtime AS boxie
RUN apt-get update && apt-get install -y --no-install-recommends e2fsprogs \
    && rm -rf /var/lib/apt/lists/*
COPY --from=restic /usr/bin/restic /usr/local/bin/restic
COPY --from=boxie-build /app /app
FROM runtime AS playground
COPY --from=playground-build /app /app
COPY tools/cli-playground/alembic.ini /app/alembic.ini
