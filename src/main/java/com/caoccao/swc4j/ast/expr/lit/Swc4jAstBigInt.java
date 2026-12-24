/*
 * Copyright (c) 2024-2026. caoccao.com Sam Cao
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

package com.caoccao.swc4j.ast.expr.lit;

import com.caoccao.swc4j.ast.Swc4jAst;
import com.caoccao.swc4j.ast.enums.Swc4jAstBigIntSign;
import com.caoccao.swc4j.ast.enums.Swc4jAstType;
import com.caoccao.swc4j.ast.interfaces.*;
import com.caoccao.swc4j.ast.visitors.ISwc4jAstVisitor;
import com.caoccao.swc4j.ast.visitors.Swc4jAstVisitorResponse;
import com.caoccao.swc4j.constants.ISwc4jConstants;
import com.caoccao.swc4j.jni2rust.*;
import com.caoccao.swc4j.span.Swc4jSpan;
import com.caoccao.swc4j.utils.AssertionUtils;
import com.caoccao.swc4j.utils.BigIntUtils;

import java.math.BigInteger;
import java.util.List;
import java.util.Optional;

/**
 * The type swc4j ast big int.
 * <p>
 * Only a TypeScript literal type such as {@code type T = -1n} has a negative BigInt. Its raw text is {@code -1n}, its sign is
 * {@link Swc4jAstBigIntSign#Minus}, and its value is {@code 1} without the sign. In an expression, {@code -1n} is a unary minus
 * with the BigInt {@code 1n}.
 * <p>
 * The API is simple by design. Only {@link #setRaw(String)} updates the other fields together. Callers are responsible for a
 * sign that fits the value and the place of the BigInt, and neither this class nor the native code checks that.
 */
@Jni2RustClass(filePath = Jni2RustFilePath.AstUtils, customFromJava = true, customToJava = true)
public class Swc4jAstBigInt
        extends Swc4jAst
        implements ISwc4jAstLit, ISwc4jAstPropName, ISwc4jAstTsLit, ISwc4jAstCoercionPrimitive {
    /**
     * The Raw.
     */
    @Jni2RustField(atom = true)
    protected Optional<String> raw;
    /**
     * The Sign.
     */
    @Jni2RustField(ignore = true)
    protected Swc4jAstBigIntSign sign;
    /**
     * The Value.
     */
    @Jni2RustField(box = true)
    protected BigInteger value;

    /**
     * Instantiates a new swc4j ast big int.
     *
     * @param sign the sign
     * @param raw  the raw
     * @param span the span
     */
    @Jni2RustMethod
    public Swc4jAstBigInt(
            Swc4jAstBigIntSign sign,
            @Jni2RustParam(optional = true) String raw,
            Swc4jSpan span) {
        super(span);
        setRaw(raw);
        setSign(sign);
    }

    /**
     * Create swc4j ast big int.
     *
     * @return the swc4j ast big int
     */
    public static Swc4jAstBigInt create() {
        return create(Swc4jAstBigIntSign.NoSign, null);
    }

    /**
     * Create swc4j ast big int with the sign {@link Swc4jAstBigIntSign#Plus}.
     * <p>
     * By design, this does not read the sign from the raw text. Use {@link #create(Swc4jAstBigIntSign, String)} for another sign.
     *
     * @param raw the raw
     * @return the swc4j ast big int
     */
    public static Swc4jAstBigInt create(String raw) {
        return create(Swc4jAstBigIntSign.Plus, raw);
    }

    /**
     * Create swc4j ast big int.
     *
     * @param sign the sign
     * @param raw  the raw
     * @return the swc4j ast big int
     */
    public static Swc4jAstBigInt create(Swc4jAstBigIntSign sign, String raw) {
        return new Swc4jAstBigInt(sign, raw, Swc4jSpan.DUMMY);
    }

    @Override
    public boolean asBoolean() {
        return !BigInteger.ZERO.equals(value);
    }

    @Override
    public byte asByte() {
        return value.byteValue();
    }

    @Override
    public double asDouble() {
        return value.doubleValue();
    }

    @Override
    public float asFloat() {
        return value.floatValue();
    }

    @Override
    public int asInt() {
        return value.intValue();
    }

    @Override
    public long asLong() {
        return value.longValue();
    }

    @Override
    public short asShort() {
        return value.shortValue();
    }

    @Override
    public String asString() {
        return toString();
    }

    @Override
    public List<ISwc4jAst> getChildNodes() {
        return EMPTY_CHILD_NODES;
    }

    /**
     * Gets raw.
     *
     * @return the raw
     */
    @Jni2RustMethod
    public Optional<String> getRaw() {
        return raw;
    }

    /**
     * Gets sign.
     *
     * @return the sign
     */
    @Jni2RustMethod
    public Swc4jAstBigIntSign getSign() {
        return sign;
    }

    @Override
    public Swc4jAstType getType() {
        return Swc4jAstType.BigInt;
    }

    /**
     * Gets value.
     *
     * @return the value
     */
    @Jni2RustMethod
    public BigInteger getValue() {
        return value;
    }

    @Override
    public boolean replaceNode(ISwc4jAst oldNode, ISwc4jAst newNode) {
        return false;
    }

    /**
     * Sets the raw BigInt literal, its numeric value and its sign.
     * <p>
     * A leading minus sign goes to the sign and not to the value.
     *
     * @param raw a BigInt literal ending in lowercase {@code n}, or null for zero without a raw spelling
     * @return this BigInt
     * @throws NumberFormatException if the supplied text is empty or malformed
     */
    public Swc4jAstBigInt setRaw(String raw) {
        this.value = BigIntUtils.parseValue(raw);
        this.sign = BigIntUtils.parseSign(raw);
        this.raw = Optional.ofNullable(raw);
        return this;
    }

    /**
     * Sets sign.
     * <p>
     * By design, this does not change the raw text and the value.
     *
     * @param sign the sign
     * @return the sign
     */
    public Swc4jAstBigInt setSign(Swc4jAstBigIntSign sign) {
        this.sign = AssertionUtils.notNull(sign, "Sign");
        return this;
    }

    /**
     * Sets value and the raw text for it.
     * <p>
     * By design, this keeps the sign. Callers set it with {@link #setSign(Swc4jAstBigIntSign)} if it changes.
     *
     * @param value the value
     * @return the value
     */
    public Swc4jAstBigInt setValue(BigInteger value) {
        this.value = AssertionUtils.notNull(value, "Value");
        raw = Optional.of(value.toString() + ISwc4jConstants.N);
        return this;
    }

    @Override
    public String toString() {
        return raw.orElseGet(() -> value.toString() + ISwc4jConstants.N);
    }

    @Override
    public Swc4jAstVisitorResponse visit(ISwc4jAstVisitor visitor) {
        return switch (visitor.visitBigInt(this)) {
            case Error -> Swc4jAstVisitorResponse.Error;
            case OkAndBreak -> Swc4jAstVisitorResponse.OkAndContinue;
            default -> super.visit(visitor);
        };
    }
}
