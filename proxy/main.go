// Relais de Temps de Jeu : l'app lui demande le nom officiel et la jaquette
// d'un jeu, et la dernière version publiée, pour que Steam, GOG et GitHub ne
// voient jamais l'adresse IP de l'utilisateur à côté des jeux auxquels il
// joue. Il renvoie vers GitHub les fichiers d'une mise à jour. Le contrat est
// dans specs/001-suivi-temps-de-jeu/contracts/proxy.md.
//
// Le relais ne journalise rien : aucune ligne n'est écrite par requête, et
// le journal d'erreurs du serveur HTTP, qui citerait l'adresse du client,
// est jeté.
package main

import (
	"fmt"
	"io"
	"log"
	"net/http"
	"os"
	"time"
)

func main() {
	port := os.Getenv("PORT")
	if port == "" {
		port = "3000"
	}
	server := &http.Server{
		Addr:              ":" + port,
		Handler:           newProxy(directTransport(), slotWait).routes(),
		ReadHeaderTimeout: 10 * time.Second,
		ErrorLog:          log.New(io.Discard, "", 0),
	}
	if err := server.ListenAndServe(); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
