/*
 * Copyright (c) 2026. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.utils;

import org.assertj.core.api.Assertions;
import org.junit.jupiter.api.Test;

import java.math.BigInteger;
import java.util.List;

public class TestBigIntUtils {
    @Test
    public void testParseRaw() {
        Assertions.assertThat(BigIntUtils.parseRaw("")).isEqualTo(BigInteger.ZERO);
        Assertions.assertThat(BigIntUtils.parseRaw(null)).isEqualTo(BigInteger.ZERO);
        Assertions.assertThat(BigIntUtils.parseRaw("1_000n")).isEqualTo(BigInteger.valueOf(1000));
        Assertions.assertThat(BigIntUtils.parseRaw("0xF_Fn")).isEqualTo(BigInteger.valueOf(255));
        Assertions.assertThat(BigIntUtils.parseRaw("0B101n")).isEqualTo(BigInteger.valueOf(5));
        Assertions.assertThat(BigIntUtils.parseRaw("0o77n")).isEqualTo(BigInteger.valueOf(63));
        Assertions.assertThat(BigIntUtils.parseRaw("0n")).isEqualTo(BigInteger.ZERO);
        // Malformed text is an error, not another number.
        for (String raw : List.of("123", "123x", "1__2n", "_1n", "1_n", "0x_1n", "0xn", "n", "12a3n", "01n", "0_1n", "0x-1n", "0x+fn", "١n", "0xGn", "0b2n")) {
            Assertions.assertThatThrownBy(() -> BigIntUtils.parseRaw(raw))
                    .as(raw)
                    .isInstanceOf(NumberFormatException.class);
        }
    }
}
