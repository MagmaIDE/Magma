(ns test-runner
  (:require [clojure.test :as t]))

(defn -main
  [& _]
  (let [{:keys [fail error]} (t/run-all-tests)]
    (when (pos? (+ fail error))
      (System/exit 1))))
