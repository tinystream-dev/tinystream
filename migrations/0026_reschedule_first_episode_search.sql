UPDATE episodes
SET next_search = CASE
    WHEN air_at > unixepoch() THEN air_at
    WHEN aired = 1 OR air_at IS NOT NULL THEN unixepoch()
END
WHERE state = 'wanted' AND attempts = 0 AND searched_at IS NULL AND next_search IS NOT NULL
  AND (
    (air_at > unixepoch() AND next_search != air_at)
    OR ((aired = 1 OR air_at <= unixepoch()) AND next_search > unixepoch())
    OR (aired = 0 AND air_at IS NULL)
  );
