# The API

Every feature of the web app is an HTTP + JSON call. The full list is built in: open `http://<server>:8484/api/docs` or the **API** page in the web app (Server settings → API). Back to the [README](../README.md).

On the API page each address opens with a click: who may call it (no sign-in, signed in, admins),
its query parameters, an example body and an example answer (real answers of a small test library),
other addresses that do the same, and the call as `curl` to copy. Most GET addresses can be tried
right there: the address is sent with your token and the answer is shown below it (JSON, text or a
picture). `GET /api/docs` has the same for scripts: `params`, `body`, `returns`, `also`, `auth`.

Sign in once, then send the token with every call:

```
POST /api/login            {"username":"me","password":"…"}   → {"token":"…"}
GET  /library/sections     X-Token: <token>
GET  /library/sections/1/all?type=movie&genre=Drama&year>=2000&unwatched=1&sort=rating:desc
GET  /library/metadata/42/children
GET  /video/transcode/42/stream.mp4?quality=720p-4&offset=600
POST /playlists            {"title":"Short comedies","kind":"smart",
                            "query":{"match_all":true,"rules":[
                              {"field":"genre","op":"is","value":"Comedy"},
                              {"field":"duration","op":"lt","value":95}],
                             "sort":"year:desc","limit":50}}
GET  /playlists?kind=smart&sort=updated_at:desc
POST /api/invites          {"email":"friend@example.com","days":7,"allowed_sections":[1]}
POST /api/downloads        {"ids":[42],"quality":"720p-4"}   → then GET /api/downloads/{id}/file
```

The token can also go in `Authorization: Bearer <token>`, but not in the address: `?token=` is
not accepted. A link that has to work on its own (a video for a player, a download) gets a
`?ticket=` from `GET /api/ticket`. Lists come
back as `{"MediaContainer": {"size": …, "Metadata": [ … ]}}`. `GET /api/filters` lists every
field, operator and sort key; `GET /api/docs` lists every call.

## AI assistants (MCP)

`POST /mcp` is an MCP server (Model Context Protocol, the Streamable HTTP transport, without
sessions or an event stream). An assistant connected to it can search, browse libraries, read
details, see Continue watching and what is playing, mark titles watched, rate them, keep the
watchlist and make playlists (smart ones too); admins can also start a scan. `api_request`
reaches every other call of the API. Everything runs with the rights of the person whose token
is used, so give the assistant its own token: **New token for a script** on the web app's
**API** page (or `POST /api/tokens {"device":"Claude"}`), and revoke it there when it is no
longer needed.

Claude Code:

```
claude mcp add --transport http lichtspiel http://<server>:8484/mcp --header "Authorization: Bearer <token>"
```

Other clients (Claude Desktop, Cursor …) take the same address and header in their MCP
settings. From outside your home network, use the HTTPS address of your reverse proxy.
