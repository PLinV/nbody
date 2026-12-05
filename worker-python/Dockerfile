FROM python:3.13-slim
WORKDIR /app

RUN useradd --system --uid 10001 --no-create-home worker

COPY requirements.txt ./
RUN pip install --no-cache-dir -r requirements.txt

COPY . . 

EXPOSE 9100

USER worker

CMD ["python", "worker.py"]
