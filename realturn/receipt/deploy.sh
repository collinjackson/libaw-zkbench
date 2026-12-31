#!/bin/zsh
# Deploys proof-check to Cloud Run as a service that holds nothing and reaches nothing: its own account with no roles, no
# secrets, and all its traffic into a network with no way out (the one libaw-arena's runner/deploy.sh makes).
# Only CALLER may call it.
#   PROJECT=... CALLER=serviceAccount:... realturn/receipt/deploy.sh
set -euo pipefail
P=${PROJECT:?} CALLER=${CALLER:?} R=${REGION:-us-central1} NET=${NET:-bot-runner} SVC=proof-check
SA=$SVC@$P.iam.gserviceaccount.com HERE=${0:A:h:h:h} REPO=${REPO:-$R-docker.pkg.dev/$P/cloud-run-source-deploy}
g() { gcloud --project $P --quiet "$@" }
g iam service-accounts describe $SA >/dev/null 2>&1 || { g iam service-accounts create $SVC --display-name "proof-check: no roles, on purpose"; sleep 10 }
IMAGE=$REPO/$SVC:$(git -C $HERE rev-parse --short=12 HEAD)$(git -C $HERE diff --quiet HEAD || echo -dirty-$(date +%H%M%S))
CTX=$(mktemp -d); mkdir -p $CTX/realturn/kit/program
cp $HERE/realturn/kit/program/IMAGE_ID $CTX/realturn/kit/program/
rsync -a --exclude target $HERE/realturn/receipt $CTX/realturn/
printf 'steps:\n- name: gcr.io/cloud-builders/docker\n  args: [build, -f, realturn/receipt/Dockerfile, -t, %s, .]\nimages: [%s]\n' $IMAGE $IMAGE > $CTX/cloudbuild.yaml
g builds submit $CTX --region $R --config $CTX/cloudbuild.yaml --suppress-logs > /dev/null; rm -rf $CTX
g run deploy $SVC --region $R --image $IMAGE --service-account $SA --no-allow-unauthenticated --execution-environment gen1 \
  --network $NET --subnet $NET --vpc-egress all-traffic --ingress all \
  --min-instances 0 --max-instances 2 --concurrency 1 --cpu 1 --memory 512Mi --timeout 15 --cpu-throttling
g run services add-iam-policy-binding $SVC --region $R --member $CALLER --role roles/run.invoker > /dev/null
echo $IMAGE; g run services describe $SVC --region $R --format 'value(status.url)'
