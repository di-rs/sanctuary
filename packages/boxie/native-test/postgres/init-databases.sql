\set ON_ERROR_STOP on
\getenv boxie_password BOXIE_DB_PASSWORD
CREATE ROLE boxie LOGIN PASSWORD :'boxie_password';
CREATE DATABASE boxie OWNER boxie;
REVOKE CONNECT ON DATABASE postgres, template1, boxie FROM PUBLIC;
GRANT CONNECT ON DATABASE boxie TO boxie;
