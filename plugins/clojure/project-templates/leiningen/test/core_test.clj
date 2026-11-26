(ns core-test
  (:require [clojure.test :refer [deftest is]]
            [core :refer [greet]]))

(deftest greets-by-name
  (is (= "Hello, world!" (greet "world"))))
