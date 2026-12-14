UPDATE albums SET sort_title = lower(sort_title) WHERE sort_title != lower(sort_title);
