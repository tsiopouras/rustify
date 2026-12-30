#!/usr/bin/env python3
"""A tiny stand-in for the Spotify Web API, accounts service and LRCLIB.

Used only to exercise and screenshot Rustify's UI without a real account:
run a *debug* build with
    RUSTIFY_API_BASE=http://127.0.0.1:8899/v1
    RUSTIFY_ACCOUNTS_BASE=http://127.0.0.1:8899
    RUSTIFY_LYRICS_BASE=http://127.0.0.1:8899
Release builds ignore these variables. All artists, songs and covers here are made up.
"""
import colorsys, io, json, random, re, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse, parse_qs

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8899
# Optional folder of .mp3 files (t0.mp3, t1.mp3, …) served as free-mode audio.
MEDIA = sys.argv[2] if len(sys.argv) > 2 else None
BASE = f"http://127.0.0.1:{PORT}"
rnd = random.Random(7)

ARTISTS = ["Aurora Vale", "Midnight Static", "Cobalt Rivers", "Juniper & Ash", "Solar Drift", "Lumen Theory",
           "Hollow Pines", "Kite Season", "Amber Coast", "Night Swimmers", "Echo Parade", "Saffron Skies"]
WORDS = ["Neon", "Gold", "Static", "Paper", "Velvet", "Ocean", "Glass", "Ember", "Silver", "Wild", "Quiet",
         "Electric", "Hollow", "Summer", "Midnight", "Crystal", "Faded", "Burning", "Northern", "Lonely"]
NOUNS = ["Hearts", "Lights", "Dreams", "Waves", "Signals", "Rivers", "Skylines", "Echoes", "Satellites",
         "Shadows", "Roads", "Fires", "Gardens", "Letters", "Horizons", "Stars"]
GENRES = ["indie pop", "dream pop", "synthwave", "alt rock", "lo-fi", "chillwave", "neo soul", "electropop"]

def img(seed, sizes=(640, 300, 64)):
    return [{"url": f"{BASE}/img/{seed}.png", "width": s, "height": s} for s in sizes]

def aid(i): return f"artist{i:02d}"

artists = [{"id": aid(i), "name": n, "uri": f"spotify:artist:{aid(i)}", "type": "artist",
            "images": img(f"a{i}"), "genres": rnd.sample(GENRES, 2)} for i, n in enumerate(ARTISTS)]

albums = []
for i in range(24):
    a = artists[i % len(artists)]
    albums.append({"id": f"album{i:02d}", "name": f"{rnd.choice(WORDS)} {rnd.choice(NOUNS)}",
                   "uri": f"spotify:album:album{i:02d}", "album_type": rnd.choice(["album", "album", "single"]),
                   "images": img(f"al{i}"), "artists": [{"id": a["id"], "name": a["name"], "uri": a["uri"]}],
                   "release_date": f"{rnd.randint(2015, 2026)}-{rnd.randint(1, 12):02d}-{rnd.randint(1, 28):02d}",
                   "total_tracks": 0, "copyrights": [{"text": f"℗ {rnd.randint(2015, 2026)} {a['name']} (fictional)"}]})

tracks = []
for i in range(400):
    al = albums[i % len(albums)]
    feat = rnd.random() < 0.15
    artists_ = list(al["artists"]) + ([{"id": artists[(i + 3) % 12]["id"], "name": artists[(i + 3) % 12]["name"],
                                        "uri": artists[(i + 3) % 12]["uri"]}] if feat else [])
    al["total_tracks"] += 1
    tracks.append({"id": f"track{i:03d}", "name": f"{rnd.choice(WORDS)} {rnd.choice(NOUNS)}" + (" (feat. friends)" if feat else ""),
                   "uri": f"spotify:track:track{i:03d}", "type": "track", "duration_ms": rnd.randint(150, 290) * 1000,
                   "explicit": rnd.random() < 0.12, "track_number": al["total_tracks"], "disc_number": 1,
                   "artists": artists_, "album": {k: al[k] for k in ("id", "name", "uri", "images", "artists", "release_date", "album_type", "total_tracks")},
                   "is_playable": i % 97 != 5})

PL_NAMES = ["Late Night Drive", "Focus Flow", "Sunday Morning", "Gym Rotation", "Indie Discoveries", "Road Trip 2026",
            "Chill Vibes", "Throwbacks", "Deep Work", "Rainy Day", "Summer Heat", "Acoustic Evenings", "Lo-fi Beats", "Party Starters"]
playlists = []
for i, n in enumerate(PL_NAMES):
    items = rnd.sample(tracks, rnd.randint(12, 140)) if i != 13 else []
    owner = {"id": "trampis", "display_name": "Trampis", "uri": "spotify:user:trampis"} if i % 5 else {"id": "gvnx", "display_name": "gvnx", "uri": "spotify:user:gvnx"}
    playlists.append({"id": f"pl{i:02d}", "name": n, "uri": f"spotify:playlist:pl{i:02d}",
                      "description": "Handpicked for you &amp; friends" if i % 3 == 0 else "",
                      "images": img(f"p{i}"), "owner": owner, "public": i % 4 != 1, "collaborative": False,
                      "snapshot_id": "snap", "items": {"total": len(items)}, "_items": items,
                      "_added": [f"2026-{rnd.randint(1, 12):02d}-{rnd.randint(1, 28):02d}T10:00:00Z" for _ in items]})

liked = tracks[:230]
liked_added = [time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() - k * 86400 * 1.7)) for k in range(len(liked))]
liked_uris = {t["uri"] for t in liked}
followed = set(a["uri"] for a in artists[:8])
saved_albums = set(a["uri"] for a in albums[:8])
shows = [{"id": f"show{i}", "name": n, "uri": f"spotify:show:show{i}", "images": img(f"s{i}"), "publisher": p,
          "description": "Conversations about music, craft and the stories behind the songs. A fictional show for testing.",
          "total_episodes": 12} for i, (n, p) in enumerate([("The Mixdown", "Studio Nine"), ("Liner Notes", "Paper Radio"), ("B-Sides Weekly", "Hollow Pines")])]

state = {"playing": True, "track": 3, "started": time.time() - 42, "paused_at": 42.0, "shuffle": False, "repeat": "context",
         "volume": 64, "device": "dev-pc", "context": "spotify:playlist:pl00", "queue": list(range(4, 14))}
devices = [{"id": "dev-pc", "name": "TRAMPIS-PC", "type": "Computer", "volume_percent": 64, "supports_volume": True},
           {"id": "dev-kitchen", "name": "Kitchen Speaker", "type": "Speaker", "volume_percent": 30, "supports_volume": True},
           {"id": "dev-phone", "name": "Pixel 9", "type": "Smartphone", "volume_percent": 100, "supports_volume": False}]

def progress():
    return (time.time() - state["started"]) * 1000 if state["playing"] else state["paused_at"] * 1000

def page(items, q, path, total=None):
    limit = int(q.get("limit", ["20"])[0]); offset = int(q.get("offset", ["0"])[0])
    chunk = items[offset:offset + limit]
    nxt = f"{BASE}{path}?offset={offset + limit}&limit={limit}" if offset + limit < len(items) else None
    return {"items": chunk, "next": nxt, "total": len(items) if total is None else total, "offset": offset, "limit": limit}

def cover(seed, size):
    from PIL import Image, ImageDraw
    r = random.Random(seed)
    h = r.random()
    c1 = [int(x * 255) for x in colorsys.hsv_to_rgb(h, 0.65, 0.9)]
    c2 = [int(x * 255) for x in colorsys.hsv_to_rgb((h + 0.12) % 1, 0.8, 0.35)]
    im = Image.new("RGB", (size, size))
    px = im.load()
    for y in range(size):
        for x in range(size):
            t = (x + y) / (2 * size)
            px[x, y] = tuple(int(c1[i] + (c2[i] - c1[i]) * t) for i in range(3))
    d = ImageDraw.Draw(im)
    for k in range(3):
        rr = r.randint(size // 8, size // 3)
        cx, cy = r.randint(0, size), r.randint(0, size)
        d.ellipse((cx - rr, cy - rr, cx + rr, cy + rr), outline=(255, 255, 255), width=max(1, size // 60))
    b = io.BytesIO(); im.save(b, "PNG"); return b.getvalue()

_cover_cache = {}

def lyrics_for(name, dur):
    words = name.split()
    lines = [f"I keep on chasing {words[0].lower()} {words[-1].lower()}", "Under the city lights tonight", "Every signal fades to gold",
             "", "We were running out of time", "Hold the moment, let it go", f"Oh, {name.lower()}", "Turn it up and sing along"]
    out, t = [], 8.0
    while t < dur / 1000 - 4:
        out.append(f"[{int(t // 60):02d}:{t % 60:05.2f}]{lines[len(out) % len(lines)]}")
        t += 4.2
    return "\n".join(out)

# Free-mode stand-ins (Audius: full songs, Deezer: previews). All made up.
AUDIUS = [{"id": f"aud{i}", "title": f"{rnd.choice(WORDS)} {rnd.choice(NOUNS)}", "duration": 40, "genre": "Electronic",
           "user": {"name": ARTISTS[i % 12], "handle": f"artist{i}"}, "permalink": f"/artist{i}/song-{i}",
           "artwork": {"150x150": f"{BASE}/img/au{i}.png", "480x480": f"{BASE}/img/au{i}.png", "1000x1000": f"{BASE}/img/au{i}.png"},
           "is_streamable": True} for i in range(8)]
DEEZER = [{"id": 1000 + i, "title": tracks[i]["name"], "duration": 210, "readable": True, "explicit_lyrics": False,
           "preview": f"{BASE}/media/t{i % 4}.mp3", "link": f"https://www.deezer.com/track/{1000 + i}",
           "artist": {"name": tracks[i]["artists"][0]["name"]},
           "album": {"title": tracks[i]["album"]["name"], "cover_small": f"{BASE}/img/al{i % 24}.png", "cover_xl": f"{BASE}/img/al{i % 24}.png"}}
          for i in range(40)]

class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass

    def send(self, code, obj=None, ctype="application/json", raw=None):
        body = raw if raw is not None else (b"" if obj is None else json.dumps(obj).encode())
        self.send_response(code)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self): self.handle_any("POST")
    def do_PUT(self): self.handle_any("PUT")
    def do_DELETE(self): self.handle_any("DELETE")
    def do_GET(self): self.handle_any("GET")

    def handle_any(self, m):
        u = urlparse(self.path); p = u.path; q = parse_qs(u.query)
        n = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(n) if n else b""
        sys.stderr.write(f"{m} {self.path} cl={self.headers.get('Content-Length')}\n")
        if p.startswith("/img/"):
            seed = p[5:-4]
            if seed not in _cover_cache: _cover_cache[seed] = cover(seed, 300)
            return self.send(200, raw=_cover_cache[seed], ctype="image/png")
        if p == "/mock/tokens":
            if "ttl" in q: state["ttl"] = int(q["ttl"][0])
            return self.send(200, {k: state.get(k) for k in ("renewals", "refused", "refresh")})
        if p == "/mock/lost":  # Spotify "forgets" that something plays (204), as it sometimes does
            state["lost"] = q["on"][0] == "1"
            return self.send(204)
        if p == "/mock/device":  # a test player joining (or updating) the device list
            d = json.loads(body); devices[:] = [x for x in devices if x["id"] != d["id"]] + [d]
            return self.send(204)
        if p == "/authorize":
            # Behave like Spotify after the user clicks "Agree": redirect back with a code.
            loc = f"{q['redirect_uri'][0]}?code=mock-code&state={q['state'][0]}"
            self.send_response(302); self.send_header("Location", loc); self.send_header("Content-Length", "0"); self.end_headers()
            return
        if p.startswith("/media/") and MEDIA:
            import os
            f = os.path.join(MEDIA, os.path.basename(p))
            if os.path.exists(f):
                return self.send(200, raw=open(f, "rb").read(), ctype="audio/mpeg")
            return self.send(404, {})
        if p == "/lb/1/validate-token":
            ok = self.headers.get("Authorization") == "Token good-token"
            return self.send(200, {"valid": ok, "user_name": "trampis" if ok else None})
        if p == "/lb/1/submit-listens":
            sys.stderr.write("LB " + body.decode() + "\n")
            return self.send(200, {"status": "ok"})
        if p.startswith("/audius/v1"):
            ap = p[len("/audius/v1"):]
            qq = q.get("query", [""])[0].lower()
            if ap == "/tracks/search":
                return self.send(200, {"data": [t for t in AUDIUS if not qq or any(w in (t["title"] + " " + t["user"]["name"]).lower() for w in qq.split())]})
            if ap == "/tracks/trending":
                return self.send(200, {"data": AUDIUS})
            m2 = re.match(r"/tracks/aud(\d+)/stream", ap)
            if m2:  # like Audius: redirect to a storage node
                self.send_response(302); self.send_header("Location", f"/media/t{int(m2.group(1)) % 4}.mp3"); self.send_header("Content-Length", "0"); self.end_headers()
                return
            return self.send(404, {})
        if p.startswith("/deezer"):
            dp = p[len("/deezer"):]
            if dp == "/search":
                qq = q.get("q", [""])[0].lower().replace('artist:', '').replace('track:', '').replace('"', '')
                hits = [t for t in DEEZER if all(w in (t["title"] + " " + t["artist"]["name"]).lower() for w in qq.split())]
                return self.send(200, {"data": hits[:25], "total": len(hits)})
            m2 = re.match(r"/track/(\d+)$", dp)
            if m2:
                return self.send(200, next((t for t in DEEZER if t["id"] == int(m2.group(1))), {"error": {"code": 800, "message": "no data"}}))
            m2 = re.match(r"/playlist/(\d+)$", dp)
            if m2:
                return self.send(200, {"title": "Deezer Mix", "tracks": {"data": DEEZER[:12]}})
            return self.send(200, {"error": {"code": 800, "message": "no data"}})
        if p == "/oembed":
            u = q.get("url", [""])[0]
            if "youtube" in u:
                return self.send(200, {"title": f"{tracks[5]['artists'][0]['name']} - {tracks[5]['name']} (Official Video)", "author_name": "Somebody"})
            m2 = re.search(r"track/track(\d+)", u)
            if m2:
                t = tracks[int(m2.group(1))]
                return self.send(200, {"title": t["name"], "type": "rich"})
            return self.send(404, {})
        if p == "/lookup":
            al = albums[0]
            return self.send(200, {"results": [{"wrapperType": "collection", "collectionName": al["name"]}] + [
                {"wrapperType": "track", "trackId": 9000 + i, "trackName": t["name"], "artistName": t["artists"][0]["name"]} for i, t in enumerate(tracks) if t["album"]["id"] == al["id"]]})
        if p == "/api/token":
            # Like Spotify: each renewal replaces the refresh token, and a used one is refused.
            sent = parse_qs(body.decode()).get("refresh_token", [None])[0]
            if sent and state.get("refresh") and sent != state["refresh"]:
                state["refused"] = state.get("refused", 0) + 1
                return self.send(400, {"error": "invalid_grant", "error_description": "Refresh token revoked"})
            state["renewals"] = state.get("renewals", 0) + 1
            state["refresh"] = f"mock-refresh-{state['renewals']}"
            return self.send(200, {"access_token": "mock", "refresh_token": state["refresh"], "expires_in": state.get("ttl", 3600), "scope": "user-read-private streaming user-read-email"})
        if p == "/api/get":
            t = next((t for t in tracks if t["name"] == q.get("track_name", [""])[0]), None)
            if not t: return self.send(404, {})
            return self.send(200, {"trackName": t["name"], "artistName": t["artists"][0]["name"], "duration": t["duration_ms"] / 1000,
                                   "instrumental": False, "syncedLyrics": lyrics_for(t["name"], t["duration_ms"]), "plainLyrics": "x"})
        if p == "/api/search": return self.send(200, [])
        if not p.startswith("/v1"): return self.send(404, {})
        p = p[3:]
        if m != "GET": return self.player_command(m, p, q, body)
        if p == "/me": return self.send(200, {"id": "trampis", "display_name": "Trampis", "images": [], "uri": "spotify:user:trampis"})
        if p == "/me/playlists": return self.send(200, page([{k: v for k, v in pl.items() if not k.startswith("_")} for pl in playlists], q, "/v1/me/playlists"))
        if p == "/me/tracks": return self.send(200, page([{"added_at": a, "track": t} for a, t in zip(liked_added, liked)], q, "/v1/me/tracks"))
        if p == "/me/albums": return self.send(200, page([{"added_at": f"2026-0{i % 9 + 1}-10T00:00:00Z", "album": a} for i, a in enumerate(albums) if a["uri"] in saved_albums], q, "/v1/me/albums"))
        if p == "/me/following": return self.send(200, {"artists": {**page([a for a in artists if a["uri"] in followed], q, "/v1/me/following"), "cursors": {}}})
        if p == "/me/shows": return self.send(200, page([{"added_at": "2026-03-01T00:00:00Z", "show": s} for s in shows], q, "/v1/me/shows"))
        if p == "/me/player/recently-played":
            return self.send(200, {"items": [{"track": tracks[(i * 7) % 60], "played_at": "2026-12-16T10:00:00Z",
                                              "context": {"type": "playlist", "uri": f"spotify:playlist:pl{i % 6:02d}"} if i % 2 else None} for i in range(20)]})
        if p.startswith("/me/top/artists"): return self.send(200, {"items": artists[::-1], "total": 12})
        if p.startswith("/me/top/tracks"): return self.send(200, {"items": tracks[40:90], "total": 50})
        if p == "/me/library/contains":
            uris = q.get("uris", [""])[0].split(",")
            return self.send(200, [u in liked_uris or u in followed or u in saved_albums for u in uris])
        if p == "/me/player":
            if state.get("lost") and "quiet" not in q: return self.send(204)
            t = tracks[state["track"]]
            dev = next(d for d in devices if d["id"] == state["device"])
            return self.send(200, {"device": {**dev, "is_active": True, "volume_percent": state["volume"]}, "repeat_state": state["repeat"],
                                   "shuffle_state": state["shuffle"], "context": {"type": "playlist", "uri": state["context"]},
                                   "progress_ms": int(progress()) % t["duration_ms"], "is_playing": state["playing"], "item": t,
                                   "currently_playing_type": "track", "actions": {"disallows": {}}})
        if p == "/me/player/devices": return self.send(200, {"devices": [{**d, "is_active": d["id"] == state["device"]} for d in devices]})
        if p == "/me/player/queue": return self.send(200, {"currently_playing": tracks[state["track"]], "queue": [tracks[i] for i in state["queue"]]})
        mm = re.match(r"/playlists/(\w+)/items", p)
        if mm:
            pl = next(x for x in playlists if x["id"] == mm.group(1))
            return self.send(200, page([{"added_at": a, "item": t} for a, t in zip(pl["_added"], pl["_items"])], q, f"/v1/playlists/{pl['id']}/items"))
        mm = re.match(r"/playlists/(\w+)$", p)
        if mm:
            pl = next((x for x in playlists if x["id"] == mm.group(1)), None)
            return self.send(200, {k: v for k, v in pl.items() if not k.startswith("_")}) if pl else self.send(404, {"error": {"status": 404, "message": "Not found"}})
        mm = re.match(r"/albums/(\w+)/tracks", p)
        if mm:
            return self.send(200, page([{k: v for k, v in t.items() if k != "album"} for t in tracks if t["album"]["id"] == mm.group(1)], q, f"/v1/albums/{mm.group(1)}/tracks"))
        mm = re.match(r"/albums/(\w+)$", p)
        if mm: return self.send(200, next(a for a in albums if a["id"] == mm.group(1)))
        mm = re.match(r"/artists/(\w+)/albums", p)
        if mm: return self.send(200, page([a for a in albums if a["artists"][0]["id"] == mm.group(1)], q, f"/v1/artists/{mm.group(1)}/albums"))
        mm = re.match(r"/artists/(\w+)$", p)
        if mm: return self.send(200, next(a for a in artists if a["id"] == mm.group(1)))
        mm = re.match(r"/shows/(\w+)/episodes", p)
        if mm:
            s = next(x for x in shows if x["id"] == mm.group(1))
            eps = [{"id": f"{s['id']}ep{k}", "name": f"Episode {12 - k}: {rnd.choice(WORDS)} {rnd.choice(NOUNS)}", "uri": f"spotify:episode:{s['id']}ep{k}",
                    "type": "episode", "duration_ms": 1000 * (1800 + k * 97), "release_date": f"2026-{12 - k % 11:02d}-01",
                    "description": "We sit down to talk about the making of the record, touring, and the songs that shaped it.",
                    "images": s["images"], "resume_point": {"fully_played": k == 3, "resume_position_ms": 600000 if k == 1 else 0}} for k in range(12)]
            return self.send(200, page(eps, q, f"/v1/shows/{s['id']}/episodes"))
        mm = re.match(r"/shows/(\w+)$", p)
        if mm: return self.send(200, next(x for x in shows if x["id"] == mm.group(1)))
        if p == "/search":
            qq = q.get("q", [""])[0].lower().replace("track:", " ").replace("artist:", " ").replace('"', " "); types = q.get("type", [""])[0].split(",")
            limit = int(q.get("limit", ["10"])[0])
            if limit > 10: return self.send(400, {"error": {"status": 400, "message": "Invalid limit"}})
            res = {}
            words = qq.split()
            if "track" in types: res["tracks"] = {"items": [t for t in tracks if all(w in (t["name"] + " " + t["artists"][0]["name"]).lower() for w in words)][:limit]}
            if "artist" in types: res["artists"] = {"items": [a for a in artists if qq in a["name"].lower()][:limit]}
            if "album" in types: res["albums"] = {"items": [a for a in albums if qq in a["name"].lower() or qq in a["artists"][0]["name"].lower()][:limit]}
            if "playlist" in types: res["playlists"] = {"items": [None] + [{k: v for k, v in pl.items() if not k.startswith("_")} for pl in playlists if qq in pl["name"].lower()][:limit]}
            if "show" in types: res["shows"] = {"items": [s for s in shows if qq in s["name"].lower()]}
            return self.send(200, res)
        return self.send(404, {"error": {"status": 404, "message": f"mock: no route {p}"}})

    def player_command(self, m, p, q, body):
        data = json.loads(body) if body else {}
        if p == "/me/player/pause":
            state["paused_at"] = progress() / 1000; state["playing"] = False
        elif p == "/me/player/play":
            state["device"] = q.get("device_id", [state["device"]])[0]
            if "uris" in data:
                uri = data["uris"][data.get("offset", {}).get("position", 0)]
                state["track"] = int(uri[-3:]); state["started"] = time.time()
            elif "context_uri" in data:
                state["context"] = data["context_uri"]; state["started"] = time.time()
                if data.get("offset", {}).get("uri"):  # like Spotify: start at that song
                    state["track"] = int(data["offset"]["uri"][-3:])
                elif "position" in data.get("offset", {}):
                    pl = next((x for x in playlists if x["uri"] == data["context_uri"]), None)
                    if pl: state["track"] = int(pl["_items"][data["offset"]["position"]]["uri"][-3:])
            else:
                state["started"] = time.time() - state["paused_at"]
            if "position_ms" in data and ("uris" in data or "context_uri" in data):
                state["started"] = time.time() - data["position_ms"] / 1000
            state["playing"] = True
        elif p == "/me/player/next":
            state["track"] = state["queue"].pop(0); state["queue"].append(state["track"] + 20); state["started"] = time.time()
        elif p == "/me/player/previous":
            state["track"] = max(0, state["track"] - 1); state["started"] = time.time()
        elif p == "/me/player/seek":
            ms = int(q["position_ms"][0]); state["started"] = time.time() - ms / 1000; state["paused_at"] = ms / 1000
        elif p == "/me/player/volume": state["volume"] = int(q["volume_percent"][0])
        elif p == "/me/player/shuffle": state["shuffle"] = q["state"][0] == "true"
        elif p == "/me/player/repeat": state["repeat"] = q["state"][0]
        elif p == "/me/player": state["device"] = data["device_ids"][0]
        elif p == "/me/player/queue": state["queue"].insert(0, int(q["uri"][0][-3:]))
        elif p == "/me/library":
            for u in q.get("uris", [""])[0].split(","):
                (liked_uris.add if m == "PUT" else liked_uris.discard)(u)
        elif p == "/me/playlists":
            pl = {"id": f"pl{len(playlists):02d}", "name": data["name"], "uri": f"spotify:playlist:pl{len(playlists):02d}", "description": data.get("description", ""),
                  "images": [], "owner": {"id": "trampis", "display_name": "Trampis"}, "public": data.get("public"), "collaborative": False,
                  "snapshot_id": "s", "items": {"total": 0}, "_items": [], "_added": []}
            playlists.insert(0, pl)
            return self.send(201, {k: v for k, v in pl.items() if not k.startswith("_")})
        elif (mm := re.match(r"/playlists/(\w+)/(items|tracks)$", p)) and m == "POST":
            pl = next((x for x in playlists if x["id"] == mm.group(1)), None)
            if pl is None: return self.send(404, {"error": {"status": 404, "message": "Not found"}})
            by_uri = {t["uri"]: t for t in tracks}
            for u in (data or {}).get("uris", []):
                if u in by_uri:
                    pl["_items"].append(by_uri[u]); pl["_added"].append("2026-12-19T07:00:00Z")
            pl["items"] = {"total": len(pl["_items"])}
            return self.send(201, {"snapshot_id": f"s{len(pl['_items'])}"})
        return self.send(204)

if __name__ == "__main__":
    print(f"mock spotify on {BASE}", flush=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), H).serve_forever()
