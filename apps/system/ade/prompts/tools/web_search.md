+++
name = "WebSearch"

[params]
query = "A few specific words. `site:example.com`, `\"exact phrase\"` and `-word` narrow the search."
freshness = "Only pages of the last day, week, month or year."
+++

Searches the web and returns up to 10 results with their titles, addresses, dates and short excerpts. An excerpt only tells which page to read: read it with `{{web_fetch_tool}}` before relying on what it says.
