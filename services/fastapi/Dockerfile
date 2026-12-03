FROM python:3.13-slim

ENV PYTHONDONTWRITEBYTECODE=1 PYTHONUNBUFFERED=1
WORKDIR /app
COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt
COPY app.py .

EXPOSE 8080
# One process per core, uvloop event loop, C HTTP parser, no access log.
CMD ["sh", "-c", "exec uvicorn app:app --host 0.0.0.0 --port 8080 --workers ${WORKERS} --loop uvloop --http httptools --no-access-log --log-level warning"]
