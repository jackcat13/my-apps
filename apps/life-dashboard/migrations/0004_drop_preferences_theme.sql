-- The design-system crate's Theme is dark-only with no theme-switching concept (Wayfinder
-- `design-system` map, ticket 6): the app no longer offers a light/dark/system choice, so the
-- column that used to back it is dropped.

ALTER TABLE preferences DROP COLUMN theme;
