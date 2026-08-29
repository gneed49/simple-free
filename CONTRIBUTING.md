# Contribuer à Simple Free

1. Pars d’une branche créée depuis `main`.
2. N’ajoute aucune donnée réelle, URL Supabase personnelle ou clé.
3. Ajoute ou adapte les tests avec le comportement.
4. Exécute les commandes de qualité indiquées dans le README.
5. Explique dans la pull request le besoin, le changement, les risques et les
   preuves de test.

Les changements de schéma se font d’abord dans
`supabase/schemas/01_simple_free.sql`, puis dans une migration générée et
relue. Toute nouvelle table exposée doit activer RLS, définir ses privilèges et
être couverte par un test avec au moins deux utilisateurs.
