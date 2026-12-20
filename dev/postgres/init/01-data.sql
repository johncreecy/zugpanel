-- The data for the test database, this runs once when the container starts

-- readings of things, one row each time a value was recorded
CREATE TABLE readings (
    id          bigserial PRIMARY KEY,
    recorded_at timestamptz      NOT NULL DEFAULT now(),
    name        text             NOT NULL,
    value       double precision NOT NULL
);

CREATE INDEX readings_by_name_and_time ON readings (name, recorded_at);

-- a temperature you can change by hand with dev/scripts/pg-set.sh, six hours of it, one reading a minute
INSERT INTO readings (recorded_at, name, value)
SELECT moment, 'temperature', round((21.5 + 2 * sin(extract(epoch FROM moment) / 1800))::numeric, 1)
FROM generate_series(now() - interval '6 hours', now(), interval '1 minute') AS moment;

-- the zugpanel tests use this role, it can only read, like a real panel should
CREATE ROLE zugpanel_reader LOGIN PASSWORD 'zugpanel-test-password';
GRANT CONNECT ON DATABASE zugpanel TO zugpanel_reader;
GRANT SELECT ON readings TO zugpanel_reader;
