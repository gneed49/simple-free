# Politique de sécurité

## Versions prises en charge

Seule la dernière release publiée reçoit les correctifs de sécurité.

## Signaler une vulnérabilité

N’ouvre pas d’issue publique avec un exploit, une clé ou des données réelles.
Utilise **Security → Report a vulnerability** dans le dépôt GitHub. Indique la
version, l’impact, les étapes minimales de reproduction et une proposition de
correction si tu en as une.

Une réception doit être confirmée sous 72 heures. La vulnérabilité est publiée
seulement après disponibilité d’un correctif ou d’une mesure de réduction du
risque.

## Secrets

Révoque immédiatement tout secret exposé, même si le commit est ensuite
supprimé. Les secrets Supabase privilégiés et les clés de signature sont
réservés aux environnements serveur/CI ; ils ne doivent jamais être placés dans
un fichier suivi par Git, une issue, un journal de build ou le binaire client.
