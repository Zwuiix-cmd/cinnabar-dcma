"""/post submits a form by itself and answers it with the app redirect, /link redirects at once, /hold stays."""
from http.server import *
R='ms-xal-0000000048183522://auth?code=test%2B1&state=a'
class H(BaseHTTPRequestHandler):
    def do_GET(s):
        if s.path=='/link': return s.redirect()
        body={'/post':'<form method=post action=/go></form><script>document.forms[0].submit()</script>'}.get(s.path,'<h1>hold</h1>').encode()
        s.send_response(200); s.send_header('Content-Type','text/html'); s.send_header('Content-Length',str(len(body))); s.end_headers(); s.wfile.write(body)
    def do_POST(s): s.rfile.read(int(s.headers.get('Content-Length') or 0)); s.redirect()
    def redirect(s): s.send_response(302); s.send_header('Location',R); s.send_header('Content-Length','0'); s.end_headers()
ThreadingHTTPServer(('0.0.0.0',8765),H).serve_forever()
