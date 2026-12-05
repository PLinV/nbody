"""Le client REST de la gateway : les 5 routes qu'utilise un worker.
Uniquement la bibliothèque standard (urllib), aucune dépendance à installer."""
import json
import urllib.error
import urllib.parse
import urllib.request

LANG = "python"


class Lost(Exception):
    """La galaxie n'est plus à nous : 409 (reprise, en pause) ou 404 (supprimée)."""

    def __init__(self, code):
        super().__init__(code)
        self.code = code


class Gateway:
    def __init__(self, base_url, worker_name, timeout=30):
        self.base = base_url.rstrip("/")
        self.worker = worker_name
        self.timeout = timeout

    def _call(self, method, path, body=None):
        """Rend (code HTTP, corps JSON si 200). Les codes 4xx/5xx ne sont PAS des exceptions ici :
        seul un problème réseau (gateway injoignable) en est une (URLError, OSError)."""
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(self.base + path, data=data, method=method)
        if data is not None:
            req.add_header("content-type", "application/json")
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as res:
                text = res.read()
                return res.status, (json.loads(text) if res.status == 200 and text else None)
        except urllib.error.HTTPError as e:  # 4xx / 5xx
            return e.code, None

    def claim(self):
        """POST /api/galaxies/claim → {galaxy, state} | None (204 : aucune galaxie libre)."""
        code, body = self._call("POST", "/api/galaxies/claim", {"worker": self.worker, "lang": LANG})
        if code == 204:
            return None
        if code != 200:
            raise RuntimeError(f"claim → {code}")
        return body

    def interactions(self, gid):
        """GET /api/galaxies/:id/interactions?worker=<nom> → [{id, type, pos, vel, mass}] (vide la file)."""
        path = f"/api/galaxies/{quote(gid)}/interactions?worker={quote(self.worker)}"
        code, body = self._call("GET", path)
        if code in (404, 409):
            raise Lost(code)
        if code != 200:
            raise RuntimeError(f"interactions → {code}")
        return body or []

    def field(self, own_id):
        """GET /api/galaxies/field → les AUTRES galaxies, en [(com, mass)]. Erreur : aucune."""
        code, body = self._call("GET", "/api/galaxies/field")
        if code != 200 or not body:
            return []
        return [(g["com"], g["mass"]) for g in body
                if g.get("id") != own_id and g.get("com") is not None and g.get("mass") is not None]

    def put_state(self, gid, state, ms, with_mass):
        """PUT /api/galaxies/:id/state → 204 (bail renouvelé) ; 404/409 → Lost."""
        body = {"worker": self.worker, "lang": LANG, "ms": ms, "step": state["step"], "t": state["t"],
                "pos": state["pos"], "vel": state["vel"]}
        if with_mass:  # le nombre de corps a changé depuis le dernier PUT
            body["mass"] = state["mass"]
        code, _ = self._call("PUT", f"/api/galaxies/{quote(gid)}/state", body)
        if code in (404, 409):
            raise Lost(code)
        if code != 204:
            raise RuntimeError(f"state → {code}")

    def release(self, gid):
        """POST /api/galaxies/:id/release (arrêt propre : la galaxie est libre tout de suite)."""
        self._call("POST", f"/api/galaxies/{quote(gid)}/release", {"worker": self.worker})


def quote(s):
    """Encodage d'un segment d'URL, comme encodeURIComponent."""
    return urllib.parse.quote(str(s), safe="")
